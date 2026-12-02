//! Cached sub-views of the home screen.
//!
//! GPUI re-runs the root view's `render` on every frame it draws (wheel scroll, hover, animation), and
//! the rail and the DM sidebar cost several milliseconds to build. Each of them lives in its own view
//! here and is wrapped in `AnyView::cached`: when only some other view is dirty (the list that is being
//! scrolled), GPUI replays the previous prepaint and paint of the rest instead of building it again.
//! Data changes that must replace a cached pane immediately invalidate that pane explicitly.
use crate::home::HomeView;
use gpui::{
    div, prelude::*, AnyElement, AnyView, Context, Entity, IntoElement, Render, StyleRefinement, WeakEntity, Window,
};

#[derive(Clone, Copy)]
pub enum Pane {
    Rail,
    DmSidebar,
}

pub struct PaneView {
    home: WeakEntity<HomeView>,
    pane: Pane,
}

impl Render for PaneView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pane = self.pane;
        let inner: AnyElement = self
            .home
            .update(cx, |home, cx| match pane {
                Pane::Rail => home.rail(cx).into_any_element(),
                Pane::DmSidebar => {
                    let vertical = home.nav_vertical();
                    home.dm_sidebar(vertical, cx).into_any_element()
                }
            })
            .unwrap_or_else(|_| div().into_any_element());
        let _ = window;
        div().size_full().flex().child(inner)
    }
}

pub struct Panes {
    rail: Entity<PaneView>,
    dms: Entity<PaneView>,
}

impl Panes {
    pub fn new(home: WeakEntity<HomeView>, cx: &mut gpui::App) -> Self {
        Self {
            rail: cx.new(|_| PaneView { home: home.clone(), pane: Pane::Rail }),
            dms: cx.new(|_| PaneView { home, pane: Pane::DmSidebar }),
        }
    }

    pub fn rail(&self) -> AnyElement {
        AnyView::from(self.rail.clone())
            .cached(StyleRefinement::default().w(gpui::px(72.0)).h_full().flex_none())
            .into_any_element()
    }

    pub fn dm_sidebar(&self) -> AnyElement {
        AnyView::from(self.dms.clone())
            .cached(StyleRefinement::default().flex_1().min_w_0().h_full())
            .into_any_element()
    }

    pub fn invalidate_dm_sidebar(&self, cx: &mut gpui::App) {
        cx.notify(self.dms.entity_id());
    }

    pub fn invalidate_rail(&self, cx: &mut gpui::App) {
        cx.notify(self.rail.entity_id());
    }
}
