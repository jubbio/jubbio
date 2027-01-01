//! `SimpleTooltip` (components/shared/SimpleTooltip.tsx), as in `tooltip.slint`: one tooltip for the
//! whole window. A trigger registers itself with `.simple_tooltip(..)`; the single layer returned by
//! `layer()` (drawn at the end of the window root) places the bubble at the trigger: centred above or
//! below it (10px gap, flipped when it does not fit) or beside it (`Side::Right`), kept 8px inside the
//! window. Bubble: `rounded-md`, `surface-raised` darkened by 20%, 13px medium text.
//!
//! ```ignore
//! div().id("save").simple_tooltip("save", "Save")
//! div().id("srv").simple_tooltip_at("srv", ["Jubbio", "12 members"], Side::Right)
//! ```
use crate::theme::Theme;
use gpui::{
    anchored, canvas, deferred, div, point, prelude::*, px, AnyElement, Bounds, Corner, FontWeight, Pixels,
    SharedString, Stateful, TextRun, Window,
};
use std::cell::RefCell;
use std::collections::HashMap;

const GAP: f32 = 10.0;
const MARGIN: f32 = 8.0;
const PADDING_X: f32 = 12.0;
pub type RichLabel=std::rc::Rc<dyn Fn(&Window)->(AnyElement,f32,f32)>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Top,
    Bottom,
    Right,
}

struct Active {
    key: SharedString,
    lines: Vec<SharedString>,
    side: Side,
    rich:Option<RichLabel>,
}

thread_local! {
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
    static BOUNDS: RefCell<HashMap<SharedString, Bounds<Pixels>>> = RefCell::new(HashMap::new());
}

fn show(key: &SharedString, lines: &[SharedString], side: Side) {
    ACTIVE.with(|active| {
        *active.borrow_mut() = Some(Active {
            key: key.clone(),
            lines: lines.to_vec(),
            side,
            rich:None,
        });
    });
}

fn hide(key: &SharedString) {
    ACTIVE.with(|active| {
        let mut active = active.borrow_mut();
        if active.as_ref().is_some_and(|a| &a.key == key) {
            *active = None;
        }
    });
}

/// Whether the tooltip registered under `key` is the one showing now. A rich tooltip whose content
/// changes while it is hovered (an image that finished loading) checks this to ask for one more paint.
pub fn is_active(key: &SharedString) -> bool {
    ACTIVE.with(|active| active.borrow().as_ref().is_some_and(|active| &active.key == key))
}

pub trait SimpleTooltip: Sized {
    fn rich_tooltip(self,key:impl Into<SharedString>,title:impl Into<SharedString>,side:Side,label:RichLabel)->Self;

    /// A single line of text above the element.
    fn simple_tooltip(self, key: impl Into<SharedString>, text: impl Into<SharedString>) -> Self {
        self.simple_tooltip_at(key, [text.into()], Side::Top)
    }

    /// `lines[0]` is the title; further lines are small tertiary text. `key` must be unique per trigger.
    fn simple_tooltip_at<L: Into<SharedString>>(
        self,
        key: impl Into<SharedString>,
        lines: impl IntoIterator<Item = L>,
        side: Side,
    ) -> Self {
        self.simple_tooltip_with(key, lines, side, |_, _, _| {})
    }

    /// Like `simple_tooltip_at`, and `extra` runs on every hover change too. An element takes only one
    /// hover listener, so a trigger that needs its own passes it here instead of calling `on_hover`.
    fn simple_tooltip_with<L: Into<SharedString>>(
        self,
        key: impl Into<SharedString>,
        lines: impl IntoIterator<Item = L>,
        side: Side,
        extra: impl Fn(bool, &mut Window, &mut gpui::App) + 'static,
    ) -> Self;
}

impl SimpleTooltip for Stateful<gpui::Div> {
    fn rich_tooltip(self,key:impl Into<SharedString>,title:impl Into<SharedString>,side:Side,label:RichLabel)->Self {
        let key=key.into();
        ACTIVE.with(|active|{if let Some(active)=active.borrow_mut().as_mut().filter(|active|active.key==key){active.rich=Some(label.clone());}});
        self.simple_tooltip_with(key,[title.into()],side,move|over,_,_|{
            if over {ACTIVE.with(|active|{if let Some(active)=active.borrow_mut().as_mut(){active.rich=Some(label.clone());}});}
        })
    }
    fn simple_tooltip_with<L: Into<SharedString>>(
        self,
        key: impl Into<SharedString>,
        lines: impl IntoIterator<Item = L>,
        side: Side,
        extra: impl Fn(bool, &mut Window, &mut gpui::App) + 'static,
    ) -> Self {
        let key: SharedString = key.into();
        let lines: Vec<SharedString> = lines.into_iter().map(Into::into).filter(|l| !l.is_empty()).collect();
        if lines.is_empty() {
            return self.on_hover(move |over, window, cx| extra(*over, window, cx));
        }
        let (hover_key, press_key, bounds_key) = (key.clone(), key.clone(), key);
        let right_press_key=press_key.clone();
        let move_key = hover_key.clone();
        let change = std::rc::Rc::new(move |over: bool, window: &mut Window, cx: &mut gpui::App| {
            if over {
                show(&hover_key, &lines, side);
                super::gif::set(&hover_key);
            } else {
                hide(&hover_key);
                super::gif::clear(&hover_key);
            }
            extra(over, window, cx);
            window.refresh();
        });
        let move_change = change.clone();
        self.on_hover_with_layout(move |over, window, cx| change(*over, window, cx))
        .on_mouse_move(move |event, window, cx| {
            if event.pressed_button.is_none()
                && window.is_window_hovered()
                && window.is_window_active()
                && !ACTIVE.with(|active| active.borrow().as_ref().is_some_and(|a| a.key == move_key))
            {
                move_change(true, window, cx);
            }
        })
        .on_mouse_down(gpui::MouseButton::Left, move |_, window, _| {
            hide(&press_key);
            window.refresh();
        })
        .on_mouse_down(gpui::MouseButton::Right,move|_,window,_|{hide(&right_press_key);window.refresh();})
        .child(
            canvas(
                move |bounds, _, _| {
                    BOUNDS.with(|map| map.borrow_mut().insert(bounds_key.clone(), bounds));
                },
                |_, _, _, _| {},
            )
            // An absolute child without insets can start below its sibling icon.
            // Match the trigger itself, including non-flex and padded buttons.
            .absolute()
            .inset_0(),
        )
    }
}

pub fn text_width(window: &Window, text: &str, size: f32, weight: FontWeight) -> f32 {
    let font = crate::theme::inter(weight);
    let run = TextRun {
        len: text.len(),
        font,
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    f32::from(
        window
            .text_system()
            .shape_line(text.to_owned().into(), px(size), &[run], None)
            .width,
    )
}

/// How many lines `text` takes when wrapped to `width` (the web's `line-clamp` decides on this).
pub fn wrapped_line_count(text_system: &gpui::WindowTextSystem, text: &str, size: f32, weight: FontWeight, width: f32) -> usize {
    let run = TextRun {
        len: text.len(),
        font: crate::theme::inter(weight),
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    text_system
        .shape_text(text.to_owned().into(), px(size), &[run], Some(px(width.max(1.0))), None)
        .map(|lines| lines.iter().map(|line| line.wrap_boundaries().len() + 1).sum())
        .unwrap_or(1)
}

/// The tooltip bubble, if a trigger is hovered. Put it last in the window root.
pub fn layer(window: &Window) -> Option<AnyElement> {
    // Windows reports WM_MOUSELEAVE independently of ordinary element hover events.
    // Its hover-status callback refreshes the window, so dismiss here without polling.
    if !window.is_window_hovered() || !window.is_window_active() {
        ACTIVE.with(|active| {
            if let Some(active) = active.borrow_mut().take() {
                super::gif::clear(&active.key);
            }
        });
        return None;
    }
    let (key, lines, side, rich) = ACTIVE.with(|a| {
        a.borrow()
            .as_ref()
            .map(|a| (a.key.clone(), a.lines.clone(), a.side, a.rich.clone()))
    })?;
    let bounds = BOUNDS.with(|map| map.borrow().get(&key).copied())?;
    // A trigger can disappear/move without delivering its final `on_hover(false)` (rows swap,
    // popovers close, virtualized lists recycle). Re-check the pointer against the recorded bounds
    // so the bubble cannot stay stuck until the user hovers and leaves again.
    if !bounds.contains(&window.mouse_position()) {
        ACTIVE.with(|active| {
            if let Some(active) = active.borrow_mut().take() {
                super::gif::clear(&active.key);
            }
        });
        return None;
    }
    let viewport = window.viewport_size();
    let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));

    let title_w = text_width(window, &lines[0], 13.0, FontWeight::MEDIUM);
    let sub_w = lines[1..]
        .iter()
        .map(|l| text_width(window, l, 11.0, FontWeight::NORMAL))
        .fold(0.0_f32, f32::max);
    let (rich_label, width, height) = if let Some(label)=rich {
        let (label,width,height)=label(window);(Some(label),width,height)
    } else {
        (
            None,
            title_w.max(sub_w) + PADDING_X * 2.0,
            if lines.len() == 1 {
                31.0
            } else {
                16.0 + 20.0 + (lines.len() - 1) as f32 * 18.0
            },
        )
    };

    let (left, top, above, bottom_edge) = (
        f32::from(bounds.left()),
        f32::from(bounds.top()),
        side == Side::Top,
        f32::from(bounds.bottom()),
    );
    let center_x = left + f32::from(bounds.size.width) / 2.0;
    let (x, y) = match side {
        Side::Right => (
            if f32::from(bounds.right())+GAP+width<=vw-MARGIN {f32::from(bounds.right())+GAP}else{left-width-GAP},
            top + (f32::from(bounds.size.height) - height) / 2.0,
        ),
        _ => {
            let fits_above = top - height - GAP >= MARGIN;
            let fits_below = bottom_edge + height + GAP <= vh - MARGIN;
            let place_above = if above {
                fits_above || !fits_below
            } else {
                !fits_below && fits_above
            };
            (
                center_x - width / 2.0,
                if place_above {
                    top - height - GAP
                } else {
                    bottom_edge + GAP
                },
            )
        }
    };
    let x = x.clamp(MARGIN, (vw - width - MARGIN).max(MARGIN));
    let y = y.clamp(MARGIN, (vh - height - MARGIN).max(MARGIN));

    let bubble = if let Some(bubble) = rich_label {
        bubble
    } else {
        let mut bubble = div()
            .relative()
            .child(crate::occluder::rounded_probe(6.0))
            .w(px(width))
            .px(px(PADDING_X))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .h(px(height))
            .rounded(px(6.0))
            .bg(crate::theme::popup_surface())
            .shadow_md()
            .text_size(px(13.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(Theme::text_primary());
        for (index, line) in lines.iter().enumerate() {
            bubble = bubble.child(
                div()
                    .whitespace_nowrap()
                    .when(index > 0, |l| {
                        l.text_size(px(11.0))
                            .font(crate::theme::inter(FontWeight::NORMAL))
                            .text_color(Theme::text_tertiary())
                    })
                    .child(line.clone()),
            );
        }
        bubble.into_any_element()
    };
    Some(
        deferred(
            anchored()
                .position(point(px(x), px(y)))
                .anchor(Corner::TopLeft)
                .child(bubble),
        )
        .with_priority(300)
        .into_any_element(),
    )
}
