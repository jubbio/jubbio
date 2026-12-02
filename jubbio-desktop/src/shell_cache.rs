//! Freezes the page behind an open overlay. A full-screen overlay (the settings panel) leaves the shell untouched,
//! but the shell was laid out, prepainted and painted again for every frame of the overlay's scroll. The shell is
//! therefore handed to its own cached view while the overlay is open: GPUI replays that view's last frame (no
//! layout, no prepaint, no paint) until it is notified, and `refresh_every` notifies it once per interval so the
//! page behind the dimmed backdrop still follows the data.
use gpui::{div, prelude::*, AnyElement, AnyView, Context, Entity, IntoElement, Render, StyleRefinement, Window};
use std::{cell::RefCell, rc::Rc, time::Duration};

/// How often the frozen shell is rebuilt while the overlay is open.
const REFRESH: Duration = Duration::from_millis(1000);

/// The view that holds the frozen shell; `slot` carries the element built this frame.
pub struct ShellView {
    slot: Rc<RefCell<Option<AnyElement>>>,
    missed: Rc<std::cell::Cell<bool>>,
}

impl Render for ShellView {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        // a cache miss: draw the newest tree; with none at hand ask for a frame that builds it (see `Frozen`)
        match self.slot.borrow_mut().take() {
            Some(tree) => tree,
            None => {
                self.missed.set(true);
                window.refresh();
                div().into_any_element()
            }
        }
    }
}

pub struct FrozenShell {
    view: Entity<ShellView>,
    slot: Rc<RefCell<Option<AnyElement>>>,
    missed: Rc<std::cell::Cell<bool>>,
    _refresh: gpui::Task<()>,
}

impl crate::home::HomeView {
    pub(crate) fn settings_overlay_open(&self) -> bool {
        self.settings_open() || self.server_settings.is_some()
            || (self.server.is_some() && (self.channel_settings.is_some() || self.category_settings.is_some()))
    }

    /// While an overlay is open: `shell` is replayed from the previous frame instead of being laid out again.
    pub(crate) fn freeze_shell(&mut self, shell: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        if self.frozen_shell.is_none() {
            let slot = Rc::new(RefCell::new(None));
            let missed = Rc::new(std::cell::Cell::new(false));
            let view = cx.new({
                let (slot, missed) = (slot.clone(), missed.clone());
                move |_| ShellView { slot, missed }
            });
            let weak = view.downgrade();
            let refresh = cx.spawn(async move |_, cx| loop {
                cx.background_executor().timer(REFRESH).await;
                if weak.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            });
            self.frozen_shell = Some(FrozenShell { view, slot, missed, _refresh: refresh });
        }
        let frozen = self.frozen_shell.as_ref().expect("created above");
        *frozen.slot.borrow_mut() = Some(shell);
        if frozen.missed.replace(false) {
            frozen.view.update(cx, |_, cx| cx.notify());
        }
        let mut style = StyleRefinement::default();
        style.size.width = Some(gpui::relative(1.0).into());
        style.size.height = Some(gpui::relative(1.0).into());
        AnyView::from(frozen.view.clone()).cached(style).into_any_element()
    }

    /// The overlay closed: the shell is drawn normally again (and rebuilt at once when the next overlay opens).
    pub(crate) fn thaw_shell(&mut self) {
        self.frozen_shell = None;
    }

    /// Rebuilds the frozen shell at the next frame (something behind the overlay changed).
    pub(crate) fn refresh_frozen_shell(&self, cx: &mut Context<Self>) {
        if let Some(frozen) = &self.frozen_shell {
            frozen.view.update(cx, |_, cx| cx.notify());
        }
    }
}
