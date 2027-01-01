//! `Select` (components/ui/select.tsx): the trigger and its popper content.
//!
//! Trigger: `border border-border-strong bg-surface-overlay/50 hover:bg-surface-overlay/70 rounded-md
//! px-3 text-sm shadow-xs`, `h-9` (`sm`: `h-8`), the value or a `text-text-muted` placeholder, then a
//! 16px chevron at 50%. Content: 4px below the trigger and at least as wide,
//! `bg-surface-raised/90 rounded-md border border-border-strong shadow-md p-1`. Item:
//! `rounded-sm py-1.5 pl-2 pr-8 text-sm hover:bg-interactive-hover`, a 16px check at `right-2` on the
//! selected one. The component keeps the open state itself.
//!
//! ```ignore
//! Select::new("language", self.language.clone())
//!     .placeholder("Language")
//!     .option("tr", "Türkçe")
//!     .option("en", "English")
//!     .on_change(cx.listener(|this, value: &SharedString, _, cx| {
//!         this.language = Some(value.clone());
//!         cx.notify();
//!     }))
//! ```
use crate::icon;
use crate::style::StyledExt;
use crate::theme::{alpha, radius, text, Theme};
use gpui::{
    canvas, deferred, div, prelude::*, px, App, Bounds, ElementId, IntoElement,
    Pixels, ScrollHandle, SharedString, Window,
};
use std::rc::Rc;

/// The picture before an option's label: a server / user picture, an icon tile or an initial.
#[derive(Clone)]
pub enum SelectLeading {
    /// A local flag or a standalone glyph (no tile).
    Asset(&'static str),
    /// A loaded picture; `radius` `None` is a circle.
    Picture { image: std::sync::Arc<gpui::RenderImage>, radius: Option<f32>, size: f32 },
    /// An icon on a rounded tile (channels, groups, direct messages).
    Tile { icon: &'static str, size: f32 },
    /// An initial on a coloured disc / tile; `gradient` is the indigo server fallback.
    Letter { text: SharedString, radius: Option<f32>, size: f32, gradient: bool },
}

impl SelectLeading {
    fn view(&self, key: &SharedString) -> gpui::AnyElement {
        match self {
            SelectLeading::Asset(path) => {
                if path.ends_with(".svg") {
                    icon(*path, 24., Theme::text_tertiary()).into_any_element()
                } else {
                    gpui::img(*path).size(px(24.)).flex_none().into_any_element()
                }
            }
            SelectLeading::Picture { image, radius, size } => {
                let picture = gpui::img(image.clone()).size(px(*size)).flex_none().object_fit(gpui::ObjectFit::Cover);
                match radius {
                    Some(radius) => picture.rounded(px(*radius)).into_any_element(),
                    None => picture.rounded_full().into_any_element(),
                }
            }
            SelectLeading::Tile { icon: path, size } => div()
                .size(px(*size))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(10.0))
                .bg(alpha(Theme::surface_inset(), 0.5))
                .child(icon(path, 16.0, Theme::text_tertiary()))
                .into_any_element(),
            SelectLeading::Letter { text, radius, size, gradient } => div()
                .id(ElementId::Name(key.clone()))
                .size(px(*size))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .when_some(*radius, |disc, radius| disc.rounded(px(radius)))
                .when(radius.is_none(), |disc| disc.rounded_full())
                .when(*gradient, |disc| {
                    disc.bg(gpui::linear_gradient(
                        135.0,
                        gpui::linear_color_stop(crate::theme::tw::indigo_500(), 0.0),
                        gpui::linear_color_stop(gpui::rgb(0x4f46e5), 1.0),
                    ))
                })
                .when(!*gradient, |disc| disc.bg(Theme::surface_overlay()))
                .text_size(px(12.0))
                .line_height(px(16.0))
                .font(crate::theme::inter(gpui::FontWeight::SEMIBOLD))
                .text_color(Theme::text_primary())
                .child(text.clone())
                .into_any_element(),
        }
    }
}

#[derive(Clone)]
struct SelectOption {
    value: SharedString,
    label: SharedString,
    disabled: bool,
    description: Option<SharedString>,
    icon: Option<(&'static str, gpui::Rgba)>,
    /// A plain 16px icon before the label (`<SelectItem><Icon className="size-4" />…</SelectItem>`).
    leading: Option<&'static str>,
    /// A picture before the label, and a hint line under it (the list only).
    visual: Option<SelectLeading>,
    hint: Option<SharedString>,
}

#[derive(IntoElement)]
pub struct Select {
    id: ElementId,
    value: Option<SharedString>,
    placeholder: SharedString,
    options: Vec<SelectOption>,
    small: bool,
    width: Option<f32>,
    disabled: bool,
    full_width: bool,
    height: Option<f32>,
    wrap_labels: bool,
    roomy_list: bool,
    rtl: bool,
    min_width: Option<f32>,
    on_change: Option<Rc<dyn Fn(&SharedString, &mut Window, &mut App)>>,
    on_open: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
    popup_bounds: Option<Rc<std::cell::Cell<Option<Bounds<Pixels>>>>>,
    hints_in_field: bool,
    look: Look,
    header: Option<gpui::AnyElement>,
    empty: Option<SharedString>,
}

/// How the trigger is drawn.
#[derive(Clone, Copy)]
enum Look {
    Field,
    Surface { background: gpui::Rgba, border: gpui::Rgba },
    Bare { hover: gpui::Rgba, chevron: gpui::Rgba },
}

#[derive(Default)]
struct SelectState {
    open: bool,
    trigger: Bounds<Pixels>,
    scroll: ScrollHandle,
}

impl Select {
    /// `value` is the selected option's value, `None` shows the placeholder.
    pub fn new(id: impl Into<ElementId>, value: impl Into<Option<SharedString>>) -> Self {
        Self {
            id: id.into(),
            value: value.into(),
            placeholder: SharedString::default(),
            options: Vec::new(),
            small: false,
            width: None,
            disabled: false,
            on_change: None,
            full_width: false,
            height: None,
            wrap_labels: false,
            roomy_list: false,
            rtl: false,
            min_width: None,
            on_open: None,
            popup_bounds: None,
            hints_in_field: false,
            look: Look::Field,
            header: None,
            empty: None,
        }
    }

    /// Allow multi-line text labels in the field and popup.
    pub fn wrap_labels(mut self) -> Self {
        self.wrap_labels = true;
        self
    }

    /// Mirror both the field and its detached list, leaving option strings intact.
    pub fn rtl(mut self, rtl: bool) -> Self {
        self.rtl = rtl;
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// `SelectItem`
    pub fn option(mut self, value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        self.options.push(SelectOption {
            value: value.into(),
            label: label.into(),
            disabled: false,
            description: None,
            icon: None,
            leading: None,
            visual: None,
            hint: None,
        });
        self
    }

    /// A picture before the label of the option added last (server avatar, channel tile …).
    pub fn option_visual(mut self, visual: SelectLeading) -> Self {
        if let Some(option) = self.options.last_mut() {
            option.visual = Some(visual);
        }
        self
    }

    /// A hint line under the label of the option added last (shown in the list, not in the field).
    pub fn option_hint(mut self, hint: impl Into<SharedString>) -> Self {
        if let Some(option) = self.options.last_mut() {
            option.hint = Some(hint.into());
        }
        self
    }

    /// Something above the options inside the open list (a search field). The caller filters the options itself.
    pub fn popup_header(mut self, header: impl IntoElement) -> Self {
        self.header = Some(header.into_any_element());
        self
    }

    /// A trigger on a surface of the page's own (`bg-surface-overlay/40 border-border-default`) instead of the field look.
    pub fn surface(mut self, background: gpui::Rgba, border: gpui::Rgba) -> Self {
        self.look = Look::Surface { background, border };
        self
    }

    /// A trigger with no box (`h-7 text-xs bg-transparent border-0 shadow-none px-2 rounded-md`): only a tint on hover.
    pub fn bare(mut self, hover: gpui::Rgba, chevron: gpui::Rgba) -> Self {
        self.look = Look::Bare { hover, chevron };
        self
    }

    /// Shows the selected option's hint line in the field as well (a taller field that sizes itself).
    pub fn hints_in_field(mut self) -> Self {
        self.hints_in_field = true;
        self
    }

    /// Shown in the open list when there are no options.
    pub fn empty_text(mut self, text: impl Into<SharedString>) -> Self {
        self.empty = Some(text.into());
        self
    }

    /// Share the deferred list's bounds with a parent that dismisses on outside presses.
    pub fn popup_bounds(mut self, bounds: Rc<std::cell::Cell<Option<Bounds<Pixels>>>>) -> Self {
        self.popup_bounds = Some(bounds);
        self
    }

    /// Called when the list opens (to focus a search field).
    pub fn on_open(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Rc::new(handler));
        self
    }

    /// A plain icon before the label of the option added last.
    pub fn option_icon(mut self, path: &'static str) -> Self {
        if let Some(option) = self.options.last_mut() {
            option.leading = Some(path);
        }
        self
    }

    /// `h-9` and the like: a trigger height other than the field default.
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    /// Tall visual options (24px flags and 12px padding), using the available
    /// space on the opening side instead of the compact menu's 320px cap.
    pub fn roomy_list(mut self) -> Self {
        self.roomy_list = true;
        self
    }

    /// `min-w-[140px]` on a `w-auto` trigger.
    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = Some(width);
        self
    }

    /// Disables the option added last (`data-[disabled]:opacity-50`).
    pub fn option_disabled(mut self) -> Self {
        if let Some(option) = self.options.last_mut() {
            option.disabled = true;
        }
        self
    }

    /// Adds a secondary line and optional leading icon to the last option.
    pub fn option_details(
        mut self,
        description: impl Into<SharedString>,
        icon: Option<(&'static str, gpui::Rgba)>,
    ) -> Self {
        if let Some(option) = self.options.last_mut() {
            option.description = Some(description.into());
            option.icon = icon;
        }
        self
    }

    /// Compact trigger (`h-9`, 36px) instead of the roomy 48px field height; an explicit `height` wins.
    pub fn compact(mut self, compact: bool) -> Self {
        if compact && self.height.is_none() {
            self.height = Some(36.0);
        }
        self
    }

    /// `size="sm"`: `h-8`.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// A fixed trigger width; it is `w-fit` otherwise.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// `onValueChange`: called with the picked option's value.
    pub fn on_change(mut self, handler: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Select {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| SelectState::default());
        let (open, trigger_bounds) = {
            let state = state.read(cx);
            (state.open && !self.disabled, state.trigger)
        };
        let selected_option = self
            .value
            .as_ref()
            .and_then(|value| self.options.iter().find(|option| &option.value == value))
            .cloned();
        let field_hints = self.hints_in_field;
        let wrap = self.wrap_labels;
        let rtl = self.rtl;
        let look = self.look;
        let detailed = selected_option
            .as_ref()
            .is_some_and(|o| o.description.is_some() || (field_hints && o.visual.is_some() && o.hint.is_some()));
        let handler = self.on_change;
        let on_open = self.on_open;
        let header = self.header;
        let empty = self.empty;
        let list_scroll = state.read(cx).scroll.clone();
        let viewport_h = f32::from(window.viewport_size().height);
        let below = viewport_h - f32::from(trigger_bounds.bottom()) - 12.0;
        let above = f32::from(trigger_bounds.top()) - 12.0;
        let open_up = below < 220.0 && above > below;
        let roomy = self.roomy_list;
        let available = if open_up { above } else { below };
        let max_h = if roomy { available.max(0.) } else { available.clamp(120., 320.) };

        if let Some(bounds) = &self.popup_bounds {
            bounds.set(None);
        }
        let content = open.then(|| {
            let close_state = state.clone();
            let no_options = self.options.is_empty();
            let items = self.options.into_iter().map(|option| {
                let row = option_content(&option, false, wrap, rtl);
                let selected = self.value.as_ref() == Some(&option.value);
                let pick = handler.clone().filter(|_| !option.disabled);
                let (item_state, value) = (state.clone(), option.value.clone());
                div()
                    .id(ElementId::Name(option.value.clone()))
                    .relative()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .py(px(6.0))
                    .when(option.visual.is_some(), |item| item.py(px(10.0)).pl(px(12.0)))
                    .when(option.description.is_some(), |item| item.py(px(10.0)))
                    .pl(px(if option.description.is_some() || option.visual.is_some() { 12.0 } else { 8.0 }))
                    .pr(px(32.0))
                    .when(rtl, |item| item.flex_row_reverse().text_right().pl(px(32.)).pr(px(12.)))
                    .when(roomy, |item| item.py(px(12.)).when(rtl, |d| d.pr(px(16.))).when(!rtl, |d| d.pl(px(16.))))
                    .radius(radius::SM)
                    .text_px(text::SM)
                    .when(!wrap, |item| item.whitespace_nowrap())
                    .when(wrap, |item| item.min_h(px(32.)).line_height(px(20.)))
                    .when(wrap && selected, |item| item.bg(Theme::interactive_hover()))
                    .when(option.disabled, |item| item.opacity(0.5))
                    .when(!option.disabled, |item| {
                        item.hover(|s| s.bg(Theme::interactive_hover()))
                            .on_click(move |_, window, cx| {
                                item_state.update(cx, |state, cx| {
                                    state.open = false;
                                    cx.notify();
                                });
                                if let Some(pick) = pick.as_ref() {
                                    pick(&value, window, cx);
                                }
                            })
                    })
                    .child(row)
                    .when(selected, |item| {
                        item.child(
                            div()
                                .absolute()
                                .map(|mark| if rtl { mark.left(px(8.)) } else { mark.right(px(8.)) })
                                .top_0()
                                .h_full()
                                .flex()
                                .items_center()
                                .child(icon("icons/lucide-check.svg", 16.0, Theme::text_tertiary())),
                        )
                    })
            });
            // Placed by layout (absolute against the trigger, as wide as it is) rather than from bounds recorded
            // on an earlier frame, so the list can never open at a stale or empty position.
            deferred(
                div()
                    .absolute()
                    .left_0()
                    .w_full()
                    .when(open_up, |wrap| wrap.bottom_full().mb(px(4.0)))
                    .when(!open_up, |wrap| wrap.top_full().mt(px(4.0)))
                    .child(
                        div()
                            .id("select-content")
                            .debug_selector(|| "select-content".into())
                            .occlude()
                            .when_some(self.popup_bounds, |popup, bounds| {
                                popup.child(canvas(
                                    move |rect, _, _| bounds.set(Some(rect.dilate(px(1.0)))),
                                    |_, _, _, _| {},
                                ).absolute().inset_0())
                            })
                            .w_full()
                            .min_w(px(128.0))
                            .max_h(px(max_h))
                            .overflow_hidden()
                            .p(px(4.0))
                            .flex()
                            .flex_col()
                            .radius(radius::MD)
                            .border_1()
                            .border_color(Theme::border_strong())
                            .bg(crate::theme::popup_surface())
                            .shadow_md()
                            .text_color(Theme::text_primary())
                            // A deferred draw leaves the root's text style behind: restate Inter.
                            .font(crate::theme::inter(gpui::FontWeight::NORMAL))
                            .on_mouse_down_out(move |event, _, cx| {
                                // A press on the trigger closes through the trigger's own click.
                                if trigger_bounds.contains(&event.position) {
                                    return;
                                }
                                close_state.update(cx, |state, cx| {
                                    state.open = false;
                                    cx.notify();
                                });
                            })
                            .children(header)
                            .when(no_options, |popup| {
                                popup.children(empty.clone().map(|text| {
                                    div().px(px(12.0)).py(px(12.0)).text_size(px(12.0)).text_color(Theme::text_muted()).child(text)
                                }))
                            })
                            .child(
                                div()
                                    .id("select-list")
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .track_scroll(&list_scroll)
                                    .child(div().flex().flex_col().children(items)),
                            )
                            .child(crate::scrollbar::div_scrollbar("select-scrollbar", &list_scroll)),
                    ),
            )
            .with_priority(250)
        });

        let (toggle_state, probe_state) = (state.clone(), state);
        div()
            .id(self.id)
            .when(!self.disabled, |trigger| crate::focus::tabbable(trigger))
            .relative()
            .flex_none()
            .when(wrap, |trigger| trigger.min_h(px(40.)).py(px(8.)).line_height(px(20.)))
            .when(!detailed && !wrap, |trigger| trigger.h(px(self.height.unwrap_or(if self.small { 32.0 } else { 48.0 }))))
            .when_some(self.min_width, |trigger, width| trigger.min_w(px(width)))
            .when(detailed, |trigger| trigger.py(px(10.0)))
            .when_some(self.width, |trigger, width| trigger.w(px(width)))
            .when(self.full_width, |trigger| trigger.w_full().min_w_0())
            // A bare trigger is as wide as its label and truncates inside a narrow parent.
            .when(matches!(look, Look::Bare { .. }), |trigger| trigger.flex_initial().min_w_0())
            .px(px(if matches!(look, Look::Bare { .. }) { 6.0 } else { 12.0 }))
            .flex()
            .items_center()
            .justify_between()
            .when(rtl, |trigger| trigger.flex_row_reverse().text_right())
            .gap(px(8.0))
            .radius(if matches!(look, Look::Bare { .. }) { radius::MD } else { radius::LG })
            .map(|trigger| match look {
                Look::Field => trigger
                    .bg(crate::field_surface::field_background(open, false))
                    .children(crate::field_surface::field_rings(open, false)),
                Look::Surface { background, border } => trigger.bg(background).border_1().border_color(border),
                Look::Bare { .. } => trigger,
            })
            .text_px(if matches!(look, Look::Bare { .. }) { text::XS } else { text::SM })
            .when(!wrap, |trigger| trigger.whitespace_nowrap())
            .when(self.disabled, |trigger| trigger.opacity(0.5))
            .when(!self.disabled, |trigger| {
                trigger
                    .cursor_pointer()
                    .hover(|s| match look {
                        Look::Field => s.bg(crate::field_surface::field_background(false, true)),
                        Look::Surface { background, .. } => s.bg(background),
                        Look::Bare { hover, .. } => s.bg(hover),
                    })
                    .on_click(move |_, window, cx| {
                        let opened = toggle_state.update(cx, |state, cx| {
                            state.open = !state.open;
                            cx.notify();
                            state.open
                        });
                        if opened {
                            if let Some(open) = on_open.as_ref() {
                                open(window, cx);
                            }
                        }
                    })
            })
            .child(match selected_option {
                Some(option) => match look {
                    Look::Bare { chevron, .. } => div().min_w_0().truncate()
                        .text_size(px(13.0)).font(crate::theme::inter(gpui::FontWeight::MEDIUM))
                        .text_color(chevron).child(option.label.clone()).into_any_element(),
                    _ => option_content(&option, !field_hints, wrap, rtl),
                },
                None => div()
                    .min_w_0()
                    .truncate()
                    .text_color(Theme::text_muted())
                    .child(self.placeholder)
                    .into_any_element(),
            })
            .child(icon(
                "icons/lucide-chevron-down.svg",
                16.0,
                match look {
                    Look::Bare { chevron, .. } => chevron,
                    _ => alpha(Theme::text_tertiary(), 0.5),
                },
            ))
            .child(
                // `inset_0` is the padding box; the trigger's bounds include its 1px border.
                canvas(
                    move |bounds, _, cx| probe_state.update(cx, |state, _| state.trigger = bounds.dilate(px(1.0))),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .children(content)
    }
}

fn option_content(option: &SelectOption, in_field: bool, wrap: bool, rtl: bool) -> gpui::AnyElement {
    if let Some(visual) = &option.visual {
        let key = SharedString::from(format!("select-letter-{}", option.value));
        return div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(12.0))
            .when(rtl, |row| row.flex_row_reverse().text_right())
            .child(visual.view(&key))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().w_full().truncate().text_size(px(14.0)).line_height(px(20.0)).font(crate::theme::inter(gpui::FontWeight::MEDIUM)).text_color(Theme::text_primary()).child(option.label.clone()))
                    .children(option.hint.clone().filter(|_| !in_field).map(|hint| {
                        div().w_full().truncate().text_size(px(12.0)).line_height(px(16.0)).text_color(Theme::text_muted()).child(hint)
                    })),
            )
            .into_any_element();
    }
    if wrap && option.description.is_none() && option.icon.is_none() {
        return div()
            .flex_1().min_w_0().flex().items_center().gap(px(8.0))
            .text_color(Theme::text_primary())
            .when(rtl, |row| row.flex_row_reverse().text_right())
            .children(option.leading.map(|path| icon(path, 16.0, Theme::text_tertiary())))
            .child(div().flex_1().min_w_0().whitespace_normal().child(option.label.clone()))
            .into_any_element();
    }
    if option.description.is_none() && option.icon.is_none() {
        if let Some(path) = option.leading {
            return div()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_color(Theme::text_primary())
                .child(icon(path, 16.0, Theme::text_primary()))
                .child(div().min_w_0().truncate().child(option.label.clone()))
                .into_any_element();
        }
        return div()
            .min_w_0()
            .truncate()
            .text_color(Theme::text_primary())
            .child(option.label.clone())
            .into_any_element();
    }
    // React's slowmode row: a 36px rounded tile tinted with the icon colour, a 13px medium label and an 11px muted
    // hint, both with `leading-tight` (1.25) and a 2px gap
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(12.0))
        .children(option.icon.map(|(path, color)| {
            div().size(px(36.0)).flex_none().rounded(px(12.0)).bg(alpha(color, 0.15))
                .flex().items_center().justify_center().child(icon(path, 18.0, color))
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(px(13.0))
                        .line_height(px(16.25))
                        .font(crate::theme::inter(gpui::FontWeight::MEDIUM))
                        .text_color(Theme::text_primary())
                        .child(option.label.clone()),
                )
                .children(option.description.as_ref().map(|description| {
                    div()
                        .min_w_0()
                        .whitespace_normal()
                        .text_size(px(11.0))
                        .line_height(px(13.75))
                        .text_color(Theme::text_muted())
                        .child(description.clone())
                })),
        )
        .into_any_element()
}
