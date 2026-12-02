//! The body of a scrolled page (settings, discover, store). A page starts from [`page`] instead of a plain `div` and gets, without any
//! configuration of its own, the scroll optimisation of the privacy page: every top-level section is built only while
//! it is (nearly) on screen — an off-screen section is replaced by a spacer of its last known height — so scrolling a
//! long page costs what a short one does (see `cull`). Whatever is added to the settings panel layout inherits it.
//!
//! Two levels, both on the same `cull` code:
//! * `.child(section)`: the section is built by the caller, the layout work for it is skipped while off screen.
//! * `.lazy(cull("key"), |visible| …)`: for sections that are expensive to build, the builder only runs while visible.
use super::cull::{self, Cull};
use gpui::{prelude::*, px, AnyElement, App, Div, ElementId, IntoElement, ParentElement, ScrollHandle, SharedString, Window};
use std::cell::RefCell;

thread_local! {
    /// The scroll area and the active tab of the frame being built; the layout sets it before it builds the page.
    static CURRENT: RefCell<Option<(ScrollHandle, &'static str)>> = const { RefCell::new(None) };
}

/// Called by the settings layout for every frame, before the page body is built.
pub fn begin(scroll: &ScrollHandle, tab: &'static str) {
    CURRENT.with(|current| *current.borrow_mut() = Some((scroll.clone(), tab)));
}

/// The cull state of the section `key` of the page being built (`key` only has to be unique within the page).
pub fn cull(window: &mut Window, cx: &mut App, key: &str) -> Cull {
    let current = CURRENT.with(|current| current.borrow().clone());
    let (scroll, tab) = current.unwrap_or_else(|| (ScrollHandle::new(), ""));
    let id: ElementId = SharedString::from(format!("settings-cull-{tab}-{key}")).into();
    cull::probe(window, cx, &scroll, id)
}

#[derive(IntoElement)]
pub struct Page {
    gap: f32,
    children: Vec<(AnyElement, bool)>,
    tweak: Option<Box<dyn FnOnce(Div) -> Div>>,
}

/// A vertical stack of sections, `space-y-8` apart.
pub fn page() -> Page {
    Page { gap: 32.0, children: Vec::new(), tweak: None }
}

impl Page {
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    /// Extra styling of the column itself (a grid span, a flex share).
    pub fn column(mut self, tweak: impl FnOnce(Div) -> Div + 'static) -> Self {
        self.tweak = Some(Box::new(tweak));
        self
    }

    /// A section that is built only while it is on screen: `build` runs when the section is visible.
    pub fn lazy(mut self, cull: Cull, build: impl FnOnce() -> AnyElement) -> Self {
        let body = cull.visible.then(build);
        self.children.push((cull.wrap(body), true));
        self
    }

    pub fn lazy_isolated(mut self, cull: Cull, build: impl FnOnce() -> AnyElement) -> Self {
        let body = cull.visible.then(build);
        self.children.push((cull.wrap_isolated(body), true));
        self
    }

    /// A section that already skips itself while off screen (it went through `cull(..).wrap(..)`): no second wrap.
    pub fn culled(mut self, section: impl IntoElement) -> Self {
        self.children.push((section.into_any_element(), true));
        self
    }

    /// Like [`Page::lazy`] for a section whose builder already ran (it only skips layout while off screen).
    pub fn lazy_built(mut self, cull: Cull, section: AnyElement) -> Self {
        let body = cull.visible.then_some(section);
        self.children.push((cull.wrap(body), true));
        self
    }
}

impl ParentElement for Page {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements.into_iter().map(|element| (element, false)));
    }
}

impl RenderOnce for Page {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut column = gpui::div().w_full().flex_none().block();
        if let Some(tweak) = self.tweak {
            column = tweak(column);
        }
        for (index, (child, culled)) in self.children.into_iter().enumerate() {
            if index != 0 && self.gap > 0.0 {
                column = column.child(gpui::div().h(px(self.gap)));
            }
            column = column.child(if culled {
                child
            } else {
                let block = cull(window, cx, &format!("auto-{index}"));
                let body = block.visible.then_some(child);
                block.wrap(body)
            });
        }
        column
    }
}
