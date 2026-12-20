//! `HoverCard` (components/ui/hover-card.tsx): a trigger that reveals a small card beside it while the
//! pointer stays over either, after `openDelay` and for `closeDelay` after it left.
//!
//! Radix's portal is replaced by an absolutely positioned child of the trigger wrapper (drawn deferred, so it is
//! above the page), which places the card by `side` / `align` / `sideOffset` like Radix does. Keep the wrapper out
//! of an `overflow_hidden` parent.

use crate::style::StyledExt;
use crate::theme::{alpha, radius, text, Theme};
use gpui::{
    div, prelude::*, px, AnyElement, App, ElementId, IntoElement, ParentElement, Window,
};
use std::time::Duration;

/// The side of the trigger the card opens on.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum HoverSide {
    Top,
    Right,
    #[default]
    Bottom,
}

/// How the card lines up with the trigger along the side.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum HoverAlign {
    Start,
    #[default]
    Center,
    End,
}

/// The two surfaces the web uses on \`HoverCardContent\`.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum HoverTone {
    /// The component's own: \`color-mix(surface-raised, black 20%)\`, \`rounded-md\`, \`p-4\`, \`shadow-md\`.
    #[default]
    Default,
    /// \`bg-surface-overlay border-border-strong\` (the slowmode info).
    Overlay,
    /// \`rounded-xl border-border-default bg-surface-raised/95 p-4 shadow-xl\` (server and discovery cards).
    Raised,
}

#[derive(IntoElement)]
pub struct HoverCard {
    id: ElementId,
    trigger: AnyElement,
    width: f32,
    side: HoverSide,
    align: HoverAlign,
    offset: f32,
    tone: HoverTone,
    padding: f32,
    open_delay: u64,
    close_delay: u64,
    enabled: bool,
    children: Vec<AnyElement>,
}

impl HoverCard {
    pub fn new(id: impl Into<ElementId>, trigger: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            trigger: trigger.into_any_element(),
            width: 256.0,
            side: HoverSide::Bottom,
            align: HoverAlign::Center,
            offset: 4.0,
            tone: HoverTone::Default,
            padding: 16.0,
            open_delay: 700,
            close_delay: 300,
            enabled: true,
            children: Vec::new(),
        }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn side(mut self, side: HoverSide) -> Self {
        self.side = side;
        self
    }

    pub fn align(mut self, align: HoverAlign) -> Self {
        self.align = align;
        self
    }

    /// \`sideOffset\` (4 by default).
    pub fn side_offset(mut self, offset: f32) -> Self {
        self.offset = offset;
        self
    }

    pub fn tone(mut self, tone: HoverTone) -> Self {
        self.tone = tone;
        self
    }

    /// \`p-2\` and the like: the card's inner padding (16 by default).
    pub fn padding(mut self, padding: f32) -> Self {
        self.padding = padding;
        self
    }

    /// \`openDelay\` / \`closeDelay\` in milliseconds (700 / 300 by default, Radix's).
    pub fn delays(mut self, open_ms: u64, close_ms: u64) -> Self {
        self.open_delay = open_ms;
        self.close_delay = close_ms;
        self
    }

    /// False: the card never opens (a description that is not clamped, a preview nobody may watch).
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

impl ParentElement for HoverCard {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

#[derive(Default)]
struct State {
    open: bool,
    trigger: bool,
    card: bool,
    /// Bumped by every hover change: a delayed open / close only applies while nothing changed since.
    generation: u64,
}

impl State {
    fn wanted(&self) -> bool {
        self.trigger || self.card
    }
}

/// Applies a hover change: the card opens \`open_delay\` after the pointer arrived and closes \`close_delay\` after it
/// left (both cards and trigger count as "over").
fn changed(state: &gpui::Entity<State>, open_delay: u64, close_delay: u64, cx: &mut App) {
    let (generation, wanted, open) = state.update(cx, |state, _| {
        state.generation += 1;
        (state.generation, state.wanted(), state.open)
    });
    if wanted == open {
        return;
    }
    let delay = Duration::from_millis(if wanted { open_delay } else { close_delay });
    let state = state.downgrade();
    cx.spawn(async move |cx| {
        if !delay.is_zero() {
            cx.background_executor().timer(delay).await;
        }
        let _ = state.update(cx, |state, cx| {
            if state.generation == generation && state.open != state.wanted() {
                state.open = state.wanted();
                cx.notify();
            }
        });
    })
    .detach();
}

impl RenderOnce for HoverCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Retire the keyed state and its timers while disabled, even if the
        // pointer was on the card when it disappeared.
        if !self.enabled {
            return div().id(self.id).relative().child(self.trigger);
        }
        let state = window.use_keyed_state((self.id.clone(), "hover-card"), cx, |_, _| State::default());
        let is_open = state.read(cx).open;
        let (open_delay, close_delay) = (self.open_delay, self.close_delay);
        let (trigger_state, card_state) = (state.clone(), state);
        let card_id = self.id.clone();
        let mut card = div()
            .id((card_id.clone(), "card"))
            .w(px(self.width))
            .p(px(self.padding))
            .text_px(text::SM)
            .text_color(Theme::text_primary())
            .occlude()
            .on_hover(move |over, _window, cx| {
                card_state.update(cx, |state, _| state.card = *over);
                changed(&card_state, open_delay, close_delay, cx);
            })
            // the card sits inside its trigger's ancestors in the element tree: without this a press on it
            // also reaches (and clicks) whatever contains the trigger
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(gpui::MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .children(self.children);
        card = match self.tone {
            // fully opaque: the web card is \`color-mix(surface-raised, black 20%)\`, never see-through
            HoverTone::Default => card
                .radius(radius::MD)
                .border_1()
                .border_color(Theme::border_default())
                .bg(crate::theme::popup_surface())
                .shadow_md(),
            HoverTone::Overlay => card
                .radius(radius::MD)
                .border_1()
                .border_color(Theme::border_strong())
                .bg(Theme::surface_overlay())
                .shadow_md(),
            HoverTone::Raised => card
                .rounded(px(12.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(gpui::Rgba { a: 1.0, ..Theme::surface_raised() })
                .shadow_xl(),
        };
        let _ = alpha;
        // The card is placed in a zero-size frame at the trigger's edge: the frame carries the side and the offset,
        // a flex row/column carries the alignment (an overflowing card grows equally to both sides when centred).
        let offset = px(self.offset);
        let frame = match self.side {
            HoverSide::Bottom => div().absolute().left_0().right_0().top_full().mt(offset).flex().flex_row(),
            HoverSide::Top => div().absolute().left_0().right_0().bottom_full().mb(offset).flex().flex_row(),
            HoverSide::Right => div().absolute().top_0().bottom_0().left_full().ml(offset).flex().flex_col(),
        };
        let frame = match (self.side, self.align) {
            (HoverSide::Right, HoverAlign::Start) => frame.justify_start(),
            (HoverSide::Right, HoverAlign::Center) => frame.justify_center(),
            (HoverSide::Right, HoverAlign::End) => frame.justify_end(),
            (_, HoverAlign::Start) => frame.justify_start(),
            (_, HoverAlign::Center) => frame.justify_center(),
            (_, HoverAlign::End) => frame.justify_end(),
        };
        // a Top card sits on the frame's bottom edge: align its row to the end of the cross axis
        let frame = if self.side == HoverSide::Top { frame.items_end() } else { frame.items_start() };
        div()
            .id(card_id)
            .relative()
            .on_hover(move |over, _window, cx| {
                trigger_state.update(cx, |state, _| state.trigger = *over);
                changed(&trigger_state, open_delay, close_delay, cx);
            })
            .child(self.trigger)
            // deferred: drawn after the rest of the page, so later siblings cannot paint over the card
            .when(is_open, |wrapper| wrapper.child(gpui::deferred(frame.child(card)).with_priority(30)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, Context, Render, TestAppContext};

    #[derive(Default)]
    struct Example {
        covered: bool,
        disabled: bool,
    }

    impl Render for Example {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(
                HoverCard::new("trigger", div().size(px(100.0)))
                    .enabled(!self.disabled)
                    .align(HoverAlign::Start)
                    .delays(0, 0)
                    .child(div().debug_selector(|| "preview".into()).size(px(60.0))),
            )
            .child(gpui::deferred(
                div().absolute().top(px(300.0)).size(px(100.0)).on_mouse_move(|_, _, cx| cx.stop_propagation())
            ).with_priority(50))
            .when(self.covered, |root| root.child(div().absolute().inset_0().occlude()))
        }
    }

    #[gpui::test]
    fn covering_the_trigger_ends_hover_without_a_mouse_move(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, _| Example::default());
        cx.simulate_mouse_move(point(px(30.0), px(30.0)), None, Default::default());
        assert!(cx.debug_bounds("preview").is_some());
        view.update(cx, |view, cx| {
            view.covered = true;
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("preview").is_none());
    }

    #[gpui::test]
    fn foreground_mouse_handler_cannot_swallow_card_leave(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| Example::default());
        cx.simulate_mouse_move(point(px(30.0), px(30.0)), None, Default::default());
        let card = cx.debug_bounds("preview").unwrap();
        cx.simulate_mouse_move(card.center(), None, Default::default());
        assert!(cx.debug_bounds("preview").is_some());
        cx.simulate_mouse_move(point(px(20.0), px(320.0)), None, Default::default());
        assert!(cx.debug_bounds("preview").is_none());
    }

    #[gpui::test]
    fn deactivating_the_window_ends_hover(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| Example::default());
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        cx.simulate_mouse_move(point(px(30.0), px(30.0)), None, Default::default());
        assert!(cx.debug_bounds("preview").is_some());
        cx.deactivate_window();
        assert!(cx.debug_bounds("preview").is_none());
    }

    #[gpui::test]
    fn disabling_while_over_card_does_not_restore_it_on_enable(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, _| Example::default());
        cx.simulate_mouse_move(point(px(30.0), px(30.0)), None, Default::default());
        let card = cx.debug_bounds("preview").unwrap();
        cx.simulate_mouse_move(card.center(), None, Default::default());
        assert!(cx.debug_bounds("preview").is_some());
        for disabled in [true, false] {
            view.update(cx, |view, cx| {
                view.disabled = disabled;
                cx.notify();
            });
            cx.run_until_parked();
            assert!(cx.debug_bounds("preview").is_none());
        }
    }
}
