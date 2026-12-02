//! `Dialog` (components/ui/dialog.tsx `DialogContent` + overlay).
//!
//! * overlay: `fixed inset-0 bg-black/70`, a press outside the card dismisses it
//! * auth style: `p-px rounded-2xl` gradient ring + `bg-surface-raised/95`; plain style
//!   (`plain()`): `bg-surface-raised border-border-default rounded-lg`
//! * close button: `absolute top-3 right-3 size-9 rounded-full bg-surface-inset/50`
//!
//! Header / body / footer helpers follow `DialogHeader` (px-6 pt-6 pb-4), `DialogBody` (px-6 pb-6 gap-5)
//! and `DialogFooter` (border-t, bg-surface-base/50, px-6 py-4).
use super::{icon, spinner};
use crate::theme::{alpha, tw, Theme};
use gpui::{
    deferred, div, linear_color_stop, linear_gradient, prelude::*, px, Animation, AnimationExt, AnyElement, App,
    BoxShadow, ClickEvent, ElementId, FontWeight, IntoElement, MouseButton, ParentElement, SharedString, Window,
};
use std::rc::Rc;
use std::time::Duration;

#[derive(IntoElement)]
pub struct Dialog {
    id: ElementId,
    plain: bool,
    /// No card chrome at all: the child paints its own surface (React's transparent
    /// `DialogContent` for the invite modal).
    bare: bool,
    show_close: bool,
    scrim: bool,
    max_w: f32,
    priority: usize,
    dismiss_on_click: bool,
    radius: Option<f32>,
    on_dismiss: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
    children: Vec<AnyElement>,
    foreground: Vec<AnyElement>,
}

impl Dialog {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            plain: false,
            bare: false,
            show_close: true,
            scrim: true,
            max_w: 448.0,
            priority: 210,
            dismiss_on_click: false,
            radius: None,
            on_dismiss: None,
            children: Vec::new(),
            foreground: Vec::new(),
        }
    }

    /// The 2FA style: a plain bordered card without the gradient ring.
    pub fn plain(mut self) -> Self {
        self.plain = true;
        self
    }

    /// No surface, border or shadow on the frame: the child provides the whole card.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    pub fn show_close(mut self, show: bool) -> Self {
        self.show_close = show;
        self
    }

    pub fn scrim(mut self, scrim: bool) -> Self {
        self.scrim = scrim;
        self
    }

    pub fn max_width(mut self, width: f32) -> Self {
        self.max_w = width;
        self
    }
    pub fn corner_radius(mut self, radius: f32) -> Self {
        self.radius = Some(radius);
        self
    }

    /// Popovers belonging to this dialog paint after its card, outside the card's clipping area.
    /// Keep them in this deferred layer: nested deferred draws are not supported by GPUI.
    pub fn foreground(mut self, element: impl IntoElement) -> Self {
        self.foreground.push(element.into_any_element());
        self
    }

    /// Paint order among the overlays (default 210, above the profile modal at 200).
    pub fn priority(mut self, priority: usize) -> Self {
        self.priority = priority;
        self
    }

    /// Dismiss on a whole click of the backdrop (press and release) instead of on the press: a
    /// dialog opened from a menu item must ignore the opening gesture's own press.
    pub fn dismiss_on_click(mut self) -> Self {
        self.dismiss_on_click = true;
        self
    }

    pub fn on_dismiss(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for Dialog {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

fn card_shadow() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: alpha(tw::black(), 0.4).into(),
        offset: gpui::point(px(0.0), px(16.0)),
        blur_radius: px(40.0),
        spread_radius: px(0.0),
    }]
}

impl RenderOnce for Dialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // while the dialog is open Tab stays inside its card
        let trap = window.use_keyed_state(ElementId::from((self.id.clone(), "focus-trap")), cx, |_, cx| cx.focus_handle()).read(cx).clone();
        crate::focus::register_trap(&trap);
        // when it opens the focus goes into the card (unless the caller already put it on a field inside), so that Escape reaches it
        let opened = window.use_keyed_state(ElementId::from((self.id.clone(), "focus-opened")), cx, |_, _| false);
        if !*opened.read(cx) {
            opened.update(cx, |opened, _| *opened = true);
            let trap = trap.clone();
            window.on_next_frame(move |window, cx| {
                if !trap.contains_focused(window, cx) {
                    window.focus(&trap);
                }
            });
        }
        let dismiss = self.on_dismiss;
        let escape = dismiss.clone();
        let (priority, on_click) = (self.priority, self.dismiss_on_click);
        let plain = self.plain;
        let bare = self.bare;
        let close_dismiss = dismiss.clone();

        // The card: auth style = gradient ring around a translucent surface.
        let content = div().relative().w_full().flex().flex_col();
        let content = if bare {
            content.children(self.children)
        } else {
            content
                .overflow_hidden()
                .rounded(px(self.radius.unwrap_or(if plain { 8.0 } else { 15.0 })))
                .when(!plain, |c| c.bg(alpha(Theme::surface_raised(), 0.95)))
                .children(self.children)
        };

        let frame = div()
            .id(self.id.clone())
            .track_focus(&trap)
            // Escape closes the dialog (one that cannot be dismissed stays)
            .on_key_down(move |event, window, cx| {
                if event.keystroke.key == "escape" {
                    if let Some(dismiss) = &escape {
                        dismiss(window, cx);
                        cx.stop_propagation();
                    }
                }
            })
            .relative()
            .w_full()
            .max_w(px(self.max_w))
            .rounded(px(if bare {
                0.0
            } else {
                self.radius.unwrap_or(if plain { 8.0 } else { 16.0 })
            }))
            .when(!bare, |f| f.shadow(card_shadow()))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when(on_click, |frame| frame.on_click(|_, _, cx| cx.stop_propagation()))
            .when(plain && !bare, |f| {
                // React `DialogContent`: `bg-surface-raised/95 rounded-lg border`.
                f.bg(alpha(Theme::surface_raised(), 0.95))
                    .border_1()
                    .border_color(Theme::border_default())
            })
            .when(!plain && !bare, |f| {
                // `p-px` gradient ring: two corner gradients stand in for the 3-stop original.
                f.p(px(1.0))
                    .bg(linear_gradient(
                        135.0,
                        linear_color_stop(alpha(Theme::border_strong(), 0.4), 0.0),
                        linear_color_stop(alpha(Theme::border_strong(), 0.0), 1.0),
                    ))
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .rounded(px(16.0))
                            .bg(linear_gradient(
                                315.0,
                                linear_color_stop(alpha(Theme::border_default(), 0.4), 0.0),
                                linear_color_stop(alpha(Theme::border_default(), 0.0), 0.6),
                            )),
                    )
            })
            .child(content)
            .when(self.show_close, |f| {
                f.child(
                    // React: `size-9 rounded-full bg-surface-inset/50 hover:bg-surface-inset/80`;
                    // the X glyph is `text-text-tertiary` (muted at rest, not full white) and lifts
                    // to `text-primary` on hover via the group.
                    div()
                        .id("dialog-close")
                        .group("dialog-close")
                        .absolute()
                        .top(px(12.0))
                        .right(px(12.0))
                        .size(px(36.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .bg(alpha(Theme::surface_inset(), 0.5))
                        .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.8)))
                        // keeps the button visible over a native video player in the dialog
                        .child(crate::occluder::probe())
                        .when_some(close_dismiss, |b, dismiss| {
                            b.on_click(move |_, window, cx| dismiss(window, cx))
                        })
                        .child(
                            icon("icons/lucide-x.svg", 20.0, Theme::text_tertiary())
                                .group_hover("dialog-close", |s| s.text_color(Theme::text_primary())),
                        ),
                )
            })
            .with_animation(
                ElementId::from((self.id.clone(), "enter")),
                Animation::new(Duration::from_millis(120)),
                |frame, delta| frame.opacity(delta),
            );

        deferred(
            div()
                .id("dialog-backdrop")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .p(px(16.0))
                // A deferred draw leaves the root's text style behind: restate Inter so the card
                // and everything inside it inherits the family again (system font otherwise).
                .font(crate::theme::inter(FontWeight::NORMAL))
                .when(self.scrim, |o| o.bg(alpha(tw::black(), 0.7)))
                .when_some(dismiss, |o, dismiss| {
                    if on_click {
                        o.on_click(move |_, window, cx| dismiss(window, cx))
                    } else {
                        o.on_mouse_down(MouseButton::Left, move |_, window, cx| dismiss(window, cx))
                    }
                })
                .child(frame)
                .children(self.foreground),
        )
        // Above the profile modal (priority 200): a confirm dialog opened from inside the
        // modal (e.g. the friends "unfriend" confirm) must sit over it, not under. Below
        // context menus (250) and the tooltip (300).
        .with_priority(priority)
    }
}

// ---------------------------------------------------------------------------
// Building blocks
// ---------------------------------------------------------------------------

/// `DialogHeader`: `px-6 pt-6 pb-4`.
pub fn dialog_header() -> gpui::Div {
    div().flex().flex_col().px(px(24.0)).pt(px(24.0)).pb(px(16.0))
}

/// `DialogBody`: `px-6 pb-6 flex-col gap-5`.
pub fn dialog_body() -> gpui::Div {
    div().flex().flex_col().gap(px(20.0)).px(px(24.0)).pb(px(24.0))
}

/// `DialogFooter`: `border-t border-border-subtle bg-surface-base/50 px-6 py-4`.
pub fn dialog_footer() -> gpui::Div {
    div()
        .flex()
        .gap(px(12.0))
        .px(px(24.0))
        .py(px(16.0))
        .border_t_1()
        .border_color(Theme::border_subtle())
        .bg(alpha(Theme::surface_base(), 0.5))
}

/// `DialogTitle`: `text-xl font-semibold` (auth) or `text-lg` (plain).
pub fn dialog_title(text: impl Into<SharedString>, size: f32) -> gpui::Div {
    div()
        .text_size(px(size))
        .line_height(px(size))
        .font(crate::theme::inter(FontWeight::SEMIBOLD))
        .text_color(Theme::text_primary())
        .child(text.into())
}

/// `DialogDescription`: `text-sm text-text-tertiary`.
pub fn dialog_description(text: impl Into<SharedString>, size: f32) -> gpui::Div {
    div()
        .text_size(px(size))
        .text_color(Theme::text_tertiary())
        .child(text.into())
}

/// Dialog button (`h-11 rounded-xl flex-1`): secondary = `bg-surface-inset/40`, primary = accent.
#[derive(IntoElement)]
pub struct DialogButton {
    id: ElementId,
    text: SharedString,
    primary: bool,
    disabled: bool,
    busy: bool,
    compact: Option<(f32, f32)>,
    outline: bool,
    trailing_icon: Option<&'static str>,
    on_click: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
}

impl DialogButton {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            primary: false,
            disabled: false,
            busy: false,
            compact: None,
            outline: false,
            trailing_icon: None,
            on_click: None,
        }
    }

    pub fn compact(mut self, height: f32, font_size: f32) -> Self {
        self.compact = Some((height, font_size));
        self
    }
    pub fn trailing_icon(mut self, path: &'static str) -> Self {
        self.trailing_icon = Some(path);
        self
    }
    pub fn outline(mut self) -> Self {
        self.outline = true;
        self
    }

    pub fn primary(mut self) -> Self {
        self.primary = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for DialogButton {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let inactive = self.disabled || self.busy;
        let (idle, hover) = if self.primary {
            (
                if self.disabled {
                    alpha(Theme::accent_primary(), 0.5)
                } else {
                    Theme::accent_primary()
                },
                if self.disabled {
                    alpha(Theme::accent_primary(), 0.5)
                } else {
                    alpha(Theme::accent_primary(), 0.9)
                },
            )
        } else {
            (alpha(Theme::surface_inset(), 0.4), Theme::interactive_muted())
        };
        let handler = self.on_click;
        let (height, font_size) = self.compact.unwrap_or((44.0, 14.0));
        let spin_id = SharedString::from(format!("{:?}-spin", self.id));
        let k = 1.0_f32;
        div()
            .id(self.id)
            .when(!self.disabled && !self.busy, |d| crate::focus::tabbable(d))
            .flex_1()
            .h(px(height * k))
            .mx(px(95.0 * (1.0 - k)))
            .my(px(22.0 * (1.0 - k)))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.0 * k))
            .rounded(px(if self.compact.is_some() { 8.0 } else { 12.0 } * k))
            .bg(if self.outline {
                alpha(Theme::surface_raised(), 0.0)
            } else {
                idle
            })
            .when(self.outline, |d| d.border_1().border_color(Theme::border_default()))
            .when(!inactive, |b| b.cursor_pointer().hover(|s| s.bg(hover)))
            .when(self.busy, |b| b.child(spinner(spin_id, 16.0 * k, tw::black())))
            .child(
                div()
                    .text_size(px(font_size * k))
                    .font(crate::theme::inter(if self.primary {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    }))
                    .text_color(if self.primary {
                        tw::black()
                    } else {
                        Theme::text_secondary()
                    })
                    .child(self.text),
            )
            .when_some(self.trailing_icon, |b, path| {
                b.child(icon(path, 16.0, Theme::text_secondary()))
            })
            .when(!inactive, |b| {
                b.when_some(handler, |b, handler| b.on_click(move |e, w, c| handler(e, w, c)))
            })
    }
}
