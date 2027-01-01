//! Shared settings shell: header, grouped navigation, content viewport and save bar.
//! Forms, API calls, translation lookup and close/dirty policies belong to the caller.
use crate::{
    icon,
    theme::{alpha, tw, Theme},
};
use gpui::{
    canvas, div, point, prelude::*, px, AnyElement, Context, ElementId, FontWeight, MouseButton, Rgba,
    ScrollHandle, SharedString, Window,
};
use std::{rc::Rc, sync::Arc};
mod content;
mod decorations;
mod header;
mod keyboard;
mod motion;
mod navigation;
mod save_bar;

pub use decorations::aside_spacer;
pub use sections::{scroll_to_section, section_anchor};
mod sections;
use decorations::{wavy_underline, ASIDE_NATURAL};
pub use motion::{PanelFrame, PanelMotion};

/// Matches the 280px desktop navigation in SettingPanelLayout.
pub const NAV_WIDTH: f32 = 280.;

/// Text supplied by the caller's translation catalog.
pub struct PanelLabels {
    pub revert: SharedString,
    pub saving: SharedString,
    pub save_changes: SharedString,
}
pub type Act<T> = Rc<dyn Fn(&mut T, &mut Window, &mut Context<T>)>;
pub type ActId<T> = Rc<dyn Fn(&'static str, &mut T, &mut Window, &mut Context<T>)>;

/// The icon of a tab: a font icon of the given size, or a picture (the Nexus badge).
#[derive(Clone)]
pub enum PanelIcon {
    Svg(&'static str, f32),
    Image(Option<Arc<gpui::RenderImage>>, f32),
}

#[derive(Clone)]
pub struct PanelTab {
    pub id: &'static str,
    pub label: String,
    pub icon: PanelIcon,
    pub group: String,
    pub sub_items: Vec<(&'static str, String)>,
    pub hide_title: bool,
    pub premium: bool,
    /// Trailing marker of the tab: the amber lock of a locked premium tab or its "Tier 3" pill.
    pub badge: PanelBadge,
}

#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub enum PanelBadge {
    #[default]
    None,
    Lock,
    Pill(String),
    Unread(u64),
}

/// Presentational layout, independent of the application's view and data stores.
pub struct SettingPanelLayout<T: 'static> {
    labels: PanelLabels,
    rtl: bool,
    direct_wheel: bool,
    /// The tab scrolls itself (a virtualized list): the panel gives it the whole content height instead of a scroller.
    own_scroll: bool,
    title: String,
    title_icon: Option<AnyElement>,
    entity_id: String,
    copied: bool,
    tabs: Vec<PanelTab>,
    active: &'static str,
    active_sub: Option<&'static str>,
    content: Option<AnyElement>,
    content_scroll: ScrollHandle,
    nav_scroll: ScrollHandle,
    /// A `sticky` aside: drawn over the scroll viewport at a fixed offset (top, element),
    /// so it never lags behind the scroll position.
    sticky: Option<(f32, AnyElement)>,
    sticky_width: Option<f32>,
    dirty: bool,
    saving: bool,
    hide_save: bool,
    invalid: bool,
    danger: Option<(String, AnyElement)>,
    footer: Option<String>,
    frozen_nav: Option<(crate::Frozen, u64)>,
    frozen_content: Option<crate::Frozen>,
    title_progress: f32,
    shake_dx: f32,
    bar_flash: f32,
    bar_enter: f32,
    fade: f32,
    overlays: Vec<AnyElement>,
    on_select: Option<ActId<T>>,
    on_close: Option<Act<T>>,
    on_escape: Option<Act<T>>,
    on_copy: Option<Act<T>>,
    on_save: Option<Act<T>>,
    on_revert: Option<Act<T>>,
}

impl<T: 'static> SettingPanelLayout<T> {
    pub fn motion(self, frame: PanelFrame, window: &mut Window) -> Self {
        if frame.animating {
            window.request_animation_frame();
        }
        self.title_progress(frame.title)
            .bar_enter(frame.bar)
            .shake(frame.shake)
            .bar_flash(frame.flash)
            .copied(frame.copied)
            .fade(frame.fade)
    }
    pub fn new(labels: PanelLabels) -> Self {
        Self {
            labels,
            rtl: false,
            direct_wheel: false,
            own_scroll: false,
            title: String::new(),
            title_icon: None,
            entity_id: String::new(),
            copied: false,
            tabs: Vec::new(),
            active: "",
            active_sub: None,
            content: None,
            content_scroll: ScrollHandle::new(),
            nav_scroll: ScrollHandle::new(),
            sticky: None,
            sticky_width: None,
            dirty: false,
            saving: false,
            hide_save: false,
            invalid: false,
            danger: None,
            footer: None,
            frozen_nav: None,
            frozen_content: None,
            title_progress: 1.0,
            shake_dx: 0.0,
            bar_flash: 0.0,
            bar_enter: 1.0,
            fade: 1.0,
            overlays: Vec::new(),
            on_select: None,
            on_close: None,
            on_escape: None,
            on_copy: None,
            on_save: None,
            on_revert: None,
        }
    }
    /// Use direct wheel input for forms that own the scrolling viewport.
    /// The active tab owns its scrolling (e.g. a `gpui::list`); its content gets the full height of the panel.
    pub fn own_scroll(mut self, own: bool) -> Self {
        self.own_scroll = own;
        self
    }

    /// Mirror the panel chrome. Each page controls its own mixed-direction content.
    pub fn rtl(mut self, rtl: bool) -> Self {
        self.rtl = rtl;
        self
    }

    pub fn direct_wheel(mut self, enabled: bool) -> Self {
        self.direct_wheel = enabled;
        self
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }
    pub fn title_icon(mut self, element: impl IntoElement) -> Self {
        self.title_icon = Some(element.into_any_element());
        self
    }
    pub fn entity_id(mut self, id: impl Into<String>) -> Self {
        self.entity_id = id.into();
        self
    }
    pub fn copied(mut self, copied: bool) -> Self {
        self.copied = copied;
        self
    }
    pub fn tabs(mut self, tabs: Vec<PanelTab>) -> Self {
        self.tabs = tabs;
        self
    }
    pub fn active(mut self, active: &'static str) -> Self {
        self.active = active;
        self
    }
    pub fn content(mut self, content: AnyElement) -> Self {
        self.content = Some(content);
        self
    }
    pub fn sticky_aside(mut self, top: f32, element: AnyElement) -> Self {
        self.sticky = Some((top, element));
        self
    }

    /// Pin a fixed-width preview inside the standard centered settings body.
    pub fn sticky_width(mut self, width: f32) -> Self {
        self.sticky_width = Some(width);
        self
    }
    /// The navigation is replayed from the previous frame while neither the tabs, the active tab / section, the theme
    /// nor `revision` (anything else the caller changes in it) changed: a scroll of the page does not lay it out again.
    pub fn frozen_nav(mut self, frozen: crate::Frozen, revision: u64) -> Self {
        self.frozen_nav = Some((frozen, revision));
        self
    }
    pub fn scroll_handles(mut self, content: &ScrollHandle, nav: &ScrollHandle) -> Self {
        self.content_scroll = content.clone();
        self.nav_scroll = nav.clone();
        self
    }
    pub fn dirty(mut self, dirty: bool) -> Self {
        self.dirty = dirty;
        self
    }
    pub fn saving(mut self, saving: bool) -> Self {
        self.saving = saving;
        self
    }
    pub fn hide_save(mut self, hide: bool) -> Self {
        self.hide_save = hide;
        self
    }
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }
    /// The row under the danger-zone heading (the logout button of the user settings).
    pub fn danger(mut self, heading: impl Into<String>, row: AnyElement) -> Self {
        self.danger = Some((heading.into(), row));
        self
    }
    pub fn footer(mut self, text: impl Into<String>) -> Self {
        self.footer = Some(text.into());
        self
    }
    /// `0..=1` draw progress of the wavy title underline (`waveDraw`).
    pub fn title_progress(mut self, progress: f32) -> Self {
        self.title_progress = progress;
        self
    }
    /// Horizontal shake offset of the card (the unsaved-changes warning).
    pub fn shake(mut self, dx: f32) -> Self {
        self.shake_dx = dx;
        self
    }
    /// `0..=1` red flash of the unsaved bar.
    pub fn bar_flash(mut self, flash: f32) -> Self {
        self.bar_flash = flash;
        self
    }
    /// `0..=1` progress of the bar's `slideUpFade` entrance.
    pub fn bar_enter(mut self, progress: f32) -> Self {
        self.bar_enter = progress;
        self
    }
    /// `0..=1` opacity of the whole panel (the 300ms open fade).
    pub fn fade(mut self, fade: f32) -> Self {
        self.fade = fade;
        self
    }
    pub fn overlay(mut self, element: AnyElement) -> Self {
        self.overlays.push(element);
        self
    }
    pub fn on_select(mut self, action: ActId<T>) -> Self {
        self.on_select = Some(action);
        self
    }
    pub fn on_close(mut self, action: Act<T>) -> Self {
        self.on_close = Some(action);
        self
    }
    /// Optional child-dialog dismissal before closing the panel; defaults to `on_close`.
    pub fn on_escape(mut self, action: Act<T>) -> Self {
        self.on_escape = Some(action);
        self
    }
    pub fn on_copy(mut self, action: Act<T>) -> Self {
        self.on_copy = Some(action);
        self
    }
    pub fn on_save(mut self, action: Act<T>) -> Self {
        self.on_save = Some(action);
        self
    }
    pub fn on_revert(mut self, action: Act<T>) -> Self {
        self.on_revert = Some(action);
        self
    }

    pub fn render(mut self, cx: &mut Context<T>) -> AnyElement {
        // the sections listed under the active tab follow the scroll position without any help from the page
        self.active_sub = self.scroll_spy();
        let on_close = self.on_close.clone();
        let backdrop_close = on_close.clone();
        let escape = self.on_escape.clone().or(on_close);
        let view = cx.weak_entity();
        let header = self.header(cx);
        // a panel that did not bring its own `Frozen` gets one per panel instance, so every settings panel (user, server,
        // channel, category) replays its navigation while the page scrolls without any setup
        if self.frozen_nav.is_none() {
            self.frozen_nav = Some((nav_frozen_for(&self.entity_id, cx), 0));
        }
        let nav_key = self.frozen_nav.as_ref().map(|(_, revision)| self.nav_key(*revision));
        let nav = self.nav(cx);
        let nav = match (self.frozen_nav.take(), nav_key) {
            (Some((frozen, _)), Some(key)) => frozen.show(key, nav, Some(NAV_WIDTH), None, self.fade < 1.0 || self.shake_dx != 0.0, cx),
            _ => nav,
        };
        let content = self.content_column(cx);
        let content = if let Some(frozen) = self.frozen_content.take() {
            use std::sync::OnceLock;
            use std::time::Instant;
            static EPOCH: OnceLock<Instant> = OnceLock::new();
            let revision = EPOCH.get_or_init(Instant::now).elapsed().as_secs();
            let content = div().size_full().flex().child(content).into_any_element();
            let key = self.nav_key(revision) ^ u64::from(f32::from(self.content_scroll.offset().y).to_bits());
            div().flex_1().min_w_0().min_h_0().child(
                frozen.show(key, content, None, None, self.fade < 1.0 || self.shake_dx != 0.0, cx),
            ).into_any_element()
        } else {
            content
        };
        let backdrop_alpha = if crate::theme::Theme::kind() == crate::theme::ThemeKind::Light {
            0.5
        } else {
            0.7
        };
        let shake = self.shake_dx;

        let card = div()
            .id("setting-panel-card")
            .occlude()
            .relative()
            .left(px(shake))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .mx_auto()
            .my(px(28.0))
            .w_full()
            .max_w(px(1280.0))
            .min_h_0()
            .flex_1()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(16.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_base())
            .shadow(vec![gpui::BoxShadow {
                color: gpui::hsla(0.0, 0.0, 0.0, 0.65),
                offset: point(px(0.0), px(24.0)),
                blur_radius: px(120.0),
                spread_radius: px(-20.0),
            }])
            .child(header)
            .child(div().flex_1().min_h_0().flex().when(self.rtl, |d| d.flex_row_reverse()).child(nav).child(content));

        // Keep the modal hitbox alive through mouse-up. Dismissing on mouse-down removed
        // it before the release and allowed the underlying screen to receive that release.
        let backdrop = div()
            .id("setting-panel-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .bg(alpha(tw::black(), backdrop_alpha))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                if let Some(close) = &backdrop_close {
                    close(this, window, cx);
                }
            }));

        div()
            .id("setting-panel")
            .occlude()
            .absolute()
            .inset_0()
            .flex()
            .px(px(16.0))
            .opacity(self.fade)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .child(backdrop)
            .child(card)
            .children(self.overlays)
            .children(escape.map(|action| keyboard::listener(view, action)))
            .into_any_element()
    }
}

impl<T: 'static> SettingPanelLayout<T> {
    /// The overlay owns input, so the unchanged content can replay its last paint.
    pub fn freeze_content(mut self, frozen: crate::Frozen) -> Self {
        self.frozen_content = Some(frozen);
        self
    }
}

thread_local! {
    /// The navigation `Frozen` of each open panel, by its entity id.
    static NAV_FROZEN: std::cell::RefCell<std::collections::HashMap<String, crate::Frozen>> = Default::default();
}

fn nav_frozen_for<T: 'static>(id: &str, cx: &mut gpui::Context<T>) -> crate::Frozen {
    NAV_FROZEN.with(|map| map.borrow_mut().entry(id.to_owned()).or_insert_with(|| crate::Frozen::new(cx)).clone())
}
