//! A part of a screen that is replayed from its previous frame instead of being laid out and painted again.
//!
//! GPUI rebuilds, lays out and paints the whole window for every frame of a scroll, hover or animation. A part that
//! does not change meanwhile (the settings panel's navigation beside a scrolling page) goes through a [`Frozen`]:
//! it is wrapped in a cached view of a fixed size and GPUI replays its last frame until the part's `key` changes
//! (or something inside it is hovered / scrolled, which notifies the cached view by itself). The element is still
//! built every frame (cheap); only the expensive layout / prepaint / paint is skipped.
use gpui::{div, prelude::*, AnyElement, AnyView, App, Context, Entity, IntoElement, Render, StyleRefinement, Window};
use std::{cell::{Cell, RefCell}, rc::Rc};

struct FrozenView {
    slot: Rc<RefCell<Option<AnyElement>>>,
    /// Set when the view had to draw without a tree (see `render`).
    missed: Rc<Cell<bool>>,
}

impl Render for FrozenView {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        // a cache miss: draw the newest tree
        match self.slot.borrow_mut().take() {
            Some(tree) => tree,
            None => {
                // Nobody has handed over a tree since the last draw (the view was re-rendered on its own, for a hover
                // or a scroll). Drawing nothing would leave the part blank until the next change, so ask for a frame
                // that rebuilds it: the owner builds its tree again and `show` replays it into this view.
                self.missed.set(true);
                window.refresh();
                div().into_any_element()
            }
        }
    }
}

#[derive(Clone)]
pub struct Frozen {
    view: Entity<FrozenView>,
    slot: Rc<RefCell<Option<AnyElement>>>,
    key: Rc<Cell<u64>>,
    missed: Rc<Cell<bool>>,
    /// Frames shown so far; the first few always draw the new tree (nothing is settled yet).
    shown: Rc<Cell<u8>>,
}

impl Frozen {
    pub fn new<T: 'static>(cx: &mut Context<T>) -> Self {
        let slot = Rc::new(RefCell::new(None));
        let missed = Rc::new(Cell::new(false));
        let view = cx.new({
            let (slot, missed) = (slot.clone(), missed.clone());
            move |_| FrozenView { slot, missed }
        });
        Self { view, slot, key: Rc::new(Cell::new(u64::MAX)), missed, shown: Rc::new(Cell::new(0)) }
    }

    /// `element` replaces the frozen part when `key` differs from the last frame's; otherwise the last frame is
    /// replayed. `width` / `height` give the part's fixed size (`None`: 100%).
    ///
    /// `live` draws the part afresh every frame. GPUI replays the *recorded* paint of a cached view, opacity and
    /// offset included, so a part cached while its surroundings fade in or shake would stay faint / displaced until
    /// something notified it; while the surroundings animate, pass `true` (the first settled frame is redrawn too).
    pub fn show(&self, key: u64, element: AnyElement, width: Option<f32>, height: Option<f32>, live: bool, cx: &mut App) -> AnyElement {
        // profiling aid: JUBBIO_NO_FREEZE draws every frozen part normally
        static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *OFF.get_or_init(|| std::env::var_os("JUBBIO_NO_FREEZE").is_some()) {
            return element;
        }
        let settling = live || self.shown.get() < 3;
        let key = key ^ (u64::from(live) << 63);
        self.shown.set(self.shown.get().saturating_add(1));
        if self.key.replace(key) != key || self.missed.replace(false) || settling {
            self.view.update(cx, |_, cx| cx.notify());
        }
        *self.slot.borrow_mut() = Some(element);
        let mut style = StyleRefinement::default();
        style.size.width = Some(width.map_or(gpui::relative(1.0).into(), |width| gpui::px(width).into()));
        style.size.height = Some(height.map_or(gpui::relative(1.0).into(), |height| gpui::px(height).into()));
        AnyView::from(self.view.clone()).cached(style).into_any_element()
    }
}
