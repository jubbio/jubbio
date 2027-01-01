//! Which row's animated pictures play: the one under the pointer (web: `isHovered` of `DMItem`,
//! `FriendCard`, `MemberItem` … plays the GIF avatar, otherwise its first frame shows).
//!
//! A row registers with `.gif_hover("key")`; a picture asks `hovered("key")` while it is built.
use gpui::{prelude::*, SharedString, Stateful};
use std::cell::RefCell;

thread_local! {
    static HOVERED: RefCell<Option<SharedString>> = const { RefCell::new(None) };
}

pub fn hovered(key: &str) -> bool {
    // JUBBIO_GIF_PLAY=1 plays every animated picture (screenshots, tests).
    static PLAY_ALL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *PLAY_ALL.get_or_init(|| std::env::var_os("JUBBIO_GIF_PLAY").is_some()) {
        return true;
    }
    HOVERED.with(|hovered| hovered.borrow().as_ref().is_some_and(|current| current.as_ref() == key))
}

pub fn set(key: &SharedString) {
    HOVERED.with(|hovered| *hovered.borrow_mut() = Some(key.clone()));
}

pub fn clear(key: &SharedString) {
    HOVERED.with(|hovered| {
        let mut hovered = hovered.borrow_mut();
        if hovered.as_ref() == Some(key) {
            *hovered = None;
        }
    });
}

pub trait GifHover: Sized {
    /// Makes the pictures that ask for `key` play while the pointer is over this element.
    fn gif_hover(self, key: impl Into<SharedString>) -> Self {
        self.gif_hover_with(key, |_, _, _| {})
    }

    /// Like `gif_hover`, and `extra` runs on every hover change too. An element takes only one hover
    /// listener, so a row that needs its own passes it here instead of calling `on_hover`.
    fn gif_hover_with(
        self,
        key: impl Into<SharedString>,
        extra: impl Fn(&bool, &mut gpui::Window, &mut gpui::App) + 'static,
    ) -> Self;
}

impl GifHover for Stateful<gpui::Div> {
    fn gif_hover_with(
        self,
        key: impl Into<SharedString>,
        extra: impl Fn(&bool, &mut gpui::Window, &mut gpui::App) + 'static,
    ) -> Self {
        let key: SharedString = key.into();
        self.on_hover(move |over, window, cx| {
            if *over {
                set(&key);
            } else {
                clear(&key);
            }
            extra(over, window, cx);
            window.refresh();
        })
    }
}
