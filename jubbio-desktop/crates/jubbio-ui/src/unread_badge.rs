//! `UnreadBadge`, `GuildUnreadIndicator`, `ChannelUnreadIndicator`
//! (components/ui/UnreadBadge.tsx).
//!
//! ```ignore
//! UnreadBadge::new(unread, mentions).size(UnreadBadgeSize::Sm)
//! GuildUnreadIndicator::new(has_unread, has_mentions)
//! ChannelUnreadIndicator::new(unread, mentions)
//! ```
use crate::style::StyledExt;
use crate::theme::{text, tw, Theme};
use gpui::{div, prelude::*, px, AnyElement, App, IntoElement, SharedString, Window};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum UnreadBadgeSize {
    Sm,
    #[default]
    Md,
    Lg,
}

/// The exact box of one screen's count capsule (React draws each of them with its own classes).
#[derive(Clone, Copy)]
struct Metrics {
    min_width: f32,
    width: Option<f32>,
    height: f32,
    font: f32,
    pad: f32,
}

#[derive(IntoElement)]
pub struct UnreadBadge {
    unread: u64,
    mentions: u64,
    dot: bool,
    size: UnreadBadgeSize,
    cap: u64,
    metrics: Option<Metrics>,
    bold: bool,
    ring: Option<(gpui::Rgba, f32)>,
    background: Option<gpui::Rgba>,
    color: Option<gpui::Rgba>,
}

impl UnreadBadge {
    pub fn new(unread: u64, mentions: u64) -> Self {
        Self {
            unread,
            mentions,
            dot: false,
            size: UnreadBadgeSize::Md,
            cap: 99,
            metrics: None,
            bold: false,
            ring: None,
            background: None,
            color: None,
        }
    }

    /// Shared count style for channel buttons, the server rail and settings alerts.
    pub fn mention(count: u64) -> Self {
        let badge = Self::new(0, count).cap(9).bold().ring(Theme::surface_base(), 2.0);
        if count > 9 {
            badge.metrics(20.0, 20.0, 12.0, 4.0)
        } else {
            badge.metrics(20.0, 20.0, 12.0, 0.0).fixed_width(20.0)
        }
    }

    /// Show a small dot instead of the unread count.
    pub fn dot(mut self) -> Self {
        self.dot = true;
        self
    }

    pub fn size(mut self, size: UnreadBadgeSize) -> Self {
        self.size = size;
        self
    }

    /// Counts above `cap` read `{cap}+` (99 by default; the rail and DM badges use 9).
    pub fn cap(mut self, cap: u64) -> Self {
        self.cap = cap;
        self
    }

    /// An exact box instead of a size preset: minimum width, height, font size and horizontal padding in pixels.
    pub fn metrics(mut self, min_width: f32, height: f32, font: f32, pad: f32) -> Self {
        self.metrics = Some(Metrics { min_width, width: None, height, font, pad });
        self
    }

    /// A fixed width (the DM card's badge is wider for `9+`); use with [`Self::metrics`].
    pub fn fixed_width(mut self, width: f32) -> Self {
        if let Some(metrics) = &mut self.metrics {
            metrics.width = Some(width);
        }
        self
    }

    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    /// A `border-2` ring in the colour of the surface behind the badge.
    pub fn ring(mut self, color: gpui::Rgba, width: f32) -> Self {
        self.ring = Some((color, width));
        self
    }

    /// Another fill than the red of a mention (e.g. the status-error red of the pending-requests count).
    pub fn background(mut self, color: gpui::Rgba) -> Self {
        self.background = Some(color);
        self
    }

    pub fn text_color(mut self, color: gpui::Rgba) -> Self {
        self.color = Some(color);
        self
    }

    fn label(&self, count: u64) -> SharedString {
        if count > self.cap {
            format!("{}+", self.cap).into()
        } else {
            count.to_string().into()
        }
    }
}

impl RenderOnce for UnreadBadge {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        if self.unread == 0 && self.mentions == 0 {
            return div().into_any_element();
        }
        if self.dot && self.mentions == 0 {
            let size = match self.size {
                UnreadBadgeSize::Sm => 8.0,
                UnreadBadgeSize::Md => 10.0,
                UnreadBadgeSize::Lg => 12.0,
            };
            return div().flex_none().size(px(size)).rounded_full().bg(tw::white()).into_any_element();
        }
        let mention = self.mentions > 0;
        let (h, text_px) = match self.size {
            UnreadBadgeSize::Sm => (16.0, 10.0),
            UnreadBadgeSize::Md => (20.0, text::XS),
            UnreadBadgeSize::Lg => (24.0, text::SM),
        };
        let metrics = self.metrics.unwrap_or(Metrics { min_width: h, width: None, height: h, font: text_px, pad: 6.0 });
        let label = self.label(if mention { self.mentions } else { self.unread });
        let mut badge = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(self.background.unwrap_or(if mention { tw::red_500() } else { Theme::surface_inset() }))
            .px(px(metrics.pad))
            .h(px(metrics.height))
            .min_w(px(metrics.min_width))
            .text_px(metrics.font)
            .text_color(self.color.unwrap_or(if mention { tw::white() } else { Theme::text_primary() }));
        if let Some(width) = metrics.width {
            badge = badge.w(px(width));
        }
        if let Some((color, width)) = self.ring {
            badge = badge.border(px(width)).border_color(color);
        }
        if self.bold {
            badge = badge.bold();
        } else if mention {
            badge = badge.semibold();
        } else {
            badge = badge.medium();
        }
        badge.child(label).into_any_element()
    }
}

/// `GuildUnreadIndicator`: the white pill on the left edge of a guild icon.
#[derive(IntoElement)]
pub struct GuildUnreadIndicator {
    unread: bool,
    mentions: bool,
    active: bool,
    /// An exact bar (the rail): its length, and where it sits.
    bar: Option<(f32, BarPlace)>,
}

/// Where the rail's bar sits in the server's cell.
#[derive(Clone, Copy)]
enum BarPlace {
    /// At `left`, centred on `centre` vertically (the vertical rail).
    Left { left: f32, centre: f32 },
    /// At `top`, centred on `centre` horizontally (the bottom bar).
    Bottom { top: f32, centre: f32 },
}

impl GuildUnreadIndicator {
    pub fn new(unread: bool, mentions: bool) -> Self {
        Self { unread, mentions, active: false, bar: None }
    }

    /// The rail's indicator: a 4px bar of an exact `length` (8 unread, 32 selected; 0 draws nothing), placed with
    /// [`Self::at_left`] or [`Self::at_bottom`].
    pub fn bar(length: f32) -> Self {
        Self { unread: true, mentions: false, active: false, bar: Some((length, BarPlace::Left { left: 0.0, centre: 22.0 })) }
    }

    /// Vertical rail: the bar's left edge and the y it is centred on.
    pub fn at_left(mut self, left: f32, centre: f32) -> Self {
        if let Some((length, _)) = self.bar {
            self.bar = Some((length, BarPlace::Left { left, centre }));
        }
        self
    }

    /// Bottom bar: the bar's top edge and the x it is centred on.
    pub fn at_bottom(mut self, top: f32, centre: f32) -> Self {
        if let Some((length, _)) = self.bar {
            self.bar = Some((length, BarPlace::Bottom { top, centre }));
        }
        self
    }

    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }
}

impl RenderOnce for GuildUnreadIndicator {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        if let Some((length, place)) = self.bar {
            if length <= 0.0 {
                return div().into_any_element();
            }
            return match place {
                BarPlace::Left { left, centre } => div()
                    .absolute()
                    .left(px(left))
                    .top(px(centre - length / 2.0))
                    .w(px(4.0))
                    .h(px(length))
                    .rounded_r(px(2.0))
                    .bg(Theme::text_primary()),
                BarPlace::Bottom { top, centre } => div()
                    .absolute()
                    .left(px(centre - length / 2.0))
                    .top(px(top))
                    .w(px(length))
                    .h(px(4.0))
                    .rounded_t(px(2.0))
                    .bg(Theme::text_primary()),
            }
            .into_any_element();
        }
        if !self.unread && !self.mentions {
            return div().into_any_element();
        }
        let height = if self.active {
            40.0
        } else if self.mentions {
            20.0
        } else {
            8.0
        };
        div()
            .absolute()
            .left_0()
            .top(px((48.0 - height) / 2.0))
            .w(px(4.0))
            .h(px(height))
            .rounded_tr(px(height / 2.0))
            .rounded_br(px(height / 2.0))
            .bg(tw::white())
            .into_any_element()
    }
}

/// The channel list's mention badge (regular unreads bold the name instead).
#[derive(IntoElement)]
pub struct ChannelUnreadIndicator {
    unread: u64,
    mentions: u64,
}

impl ChannelUnreadIndicator {
    pub fn new(unread: u64, mentions: u64) -> Self {
        Self { unread, mentions }
    }
}

impl RenderOnce for ChannelUnreadIndicator {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        if self.unread == 0 && self.mentions == 0 {
            return div().into_any_element();
        }
        let mut row = div().flex().items_center().gap(px(4.0));
        if self.mentions > 0 {
            row = row.child(UnreadBadge::new(0, self.mentions).size(UnreadBadgeSize::Sm));
        }
        row.into_any_element()
    }
}

impl From<UnreadBadge> for AnyElement {
    fn from(badge: UnreadBadge) -> Self {
        badge.into_any_element()
    }
}
