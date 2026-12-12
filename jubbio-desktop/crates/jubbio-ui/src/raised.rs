//! The raised edge of the web's `.dev-ui` cards (src/index.css): a bright top edge and faint side
//! edges and a barely visible bottom line.
//!
//! CSS draws it as an inset box shadow; GPUI has no inset shadows, so it is an overlay that fills the
//! card and is added as its LAST child. Painting above the content keeps the edge visible over
//! banner and preview images, which is also what the web's `::after` variant for `overflow-hidden`
//! cards does. The overlay takes no layout space and never catches the mouse.
//!
//! ```ignore
//! div()
//!     .id("card").group("card").relative().overflow_hidden().rounded(px(16.0))
//!     .bg(alpha(Theme::surface_overlay(), 0.4))
//!     .child(raised_fill(16.0))
//!     .child(banner)
//!     .child(body)
//!     .child(raised_edge(16.0).hover_group("card"))
//! ```
//! The card must not draw its own `border_1()`: the edge IS its border.
use crate::theme::{alpha, Theme};
use gpui::{div, px, Div, InteractiveElement, Rgba, SharedString, Styled};

/// Edge strengths as `(top, side, top hover, side hover)`: the web's values (card 0.10 / 0.035, tab and
/// button 0.12 / 0.04, ghost 0.08 / 0.03) times 1.5. Times 1 read as too faint on GPUI's 1px edges and
/// times 2.2 as too strong.
const NEUTRAL: (f32, f32, f32, f32) = (gpui::RAISED_TOP, gpui::RAISED_SIDE, 0.22, 0.08);
/// The active tab / segment and the outline and secondary buttons.
const ACTIVE: (f32, f32, f32, f32) = (0.18, 0.06, 0.24, 0.09);
/// A ghost button's edge, shown only while it is hovered.
const GHOST: (f32, f32) = (0.12, 0.045);
/// A tinted card (the store's pink team favourites): the web's 0.32 / 0.10 (hover 0.50 / 0.16) times 1.3.
const TINT: (f32, f32, f32, f32) = (0.42, 0.14, 0.65, 0.21);

fn white(alpha: f32) -> Rgba {
    Rgba { r: 1.0, g: 1.0, b: 1.0, a: alpha }
}

/// The web's `linear-gradient(to bottom, white/0.04, white/0.01)` card fill. GPUI has one background
/// per element, so it is a layer added as the FIRST child (behind the content), on top of the card's
/// own `bg`. Pair it with [`raised_edge`], which goes last.
pub fn raised_fill(radius: f32) -> Div {
    // The edge and fill are white: a light theme keeps its plain border (see `raised_edge`) and no fill.
    if !Theme::is_dark() {
        return div().absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)).bottom(px(0.0)).rounded(px(radius));
    }
    div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .bottom(px(0.0))
        .rounded(px(radius))
        .bg(gpui::linear_gradient(
            180.0,
            gpui::linear_color_stop(white(gpui::RAISED_FILL_TOP), 0.0),
            gpui::linear_color_stop(white(gpui::RAISED_FILL_BOTTOM), 1.0),
        ))
}

/// The web's active-tab fill (`from-white/[0.07] to-white/[0.02]`): the highlight of the selected tab
/// or segment, painted on the bar behind it. Add [`RaisedEdge::active`] as its last child.
pub fn raised_active_bg() -> gpui::Background {
    if !Theme::is_dark() {
        let ink = |a: f32| Rgba { r: 0.0, g: 0.0, b: 0.0, a };
        return gpui::linear_gradient(180.0, gpui::linear_color_stop(ink(0.06), 0.0), gpui::linear_color_stop(ink(0.03), 1.0));
    }
    gpui::linear_gradient(
        180.0,
        gpui::linear_color_stop(white(0.07), 0.0),
        gpui::linear_color_stop(white(0.02), 1.0),
    )
}

/// The web's hover fill of an outline / secondary button (`white/0.11` to `white/0.04`).
pub fn raised_hover_bg() -> gpui::Background {
    gpui::linear_gradient(
        180.0,
        gpui::linear_color_stop(white(0.11), 0.0),
        gpui::linear_color_stop(white(0.04), 1.0),
    )
}

/// Resting and hovered fills for a tinted raised button.
pub fn raised_tinted_fills(color: Rgba) -> (gpui::Background, gpui::Background) {
    let gradient = |top, bottom| {
        gpui::linear_gradient(
            180.0,
            gpui::linear_color_stop(alpha(color, top), 0.0),
            gpui::linear_color_stop(alpha(color, bottom), 1.0),
        )
    };
    if Theme::is_dark() {
        (gradient(0.14, 0.05), gradient(0.22, 0.09))
    } else {
        (gradient(0.10, 0.10), gradient(0.16, 0.16))
    }
}

/// The web's hover fill of a ghost button (`white/0.05` to `white/0.015`).
pub fn raised_ghost_hover_bg() -> gpui::Background {
    gpui::linear_gradient(
        180.0,
        gpui::linear_color_stop(white(0.05), 0.0),
        gpui::linear_color_stop(white(0.015), 1.0),
    )
}

/// The raised edge of a card whose corners are rounded by `radius`.
pub fn raised_edge(radius: f32) -> RaisedEdge {
    RaisedEdge { radius, tint: None, active: false, ghost: false, hover_group: None }
}

pub struct RaisedEdge {
    radius: f32,
    tint: Option<Rgba>,
    active: bool,
    ghost: bool,
    hover_group: Option<SharedString>,
}

impl RaisedEdge {
    /// Draw the edge in `color` (stronger than the neutral one) instead of white.
    pub fn tint(mut self, color: Rgba) -> Self {
        self.tint = Some(color);
        self
    }

    /// The edge of an active tab / segment (a little brighter than a card's).
    pub fn active(mut self) -> Self {
        self.active = true;
        self
    }

    /// A ghost button's edge: invisible until the element carrying `.group(name)` (see
    /// [`Self::hover_group`]) is hovered.
    pub fn ghost(mut self) -> Self {
        self.ghost = true;
        self
    }

    /// Brighten the edge while the element carrying `.group(name)` is hovered.
    pub fn hover_group(mut self, name: impl Into<SharedString>) -> Self {
        self.hover_group = Some(name.into());
        self
    }

    fn colour(&self, alpha: f32) -> Rgba {
        let base = self.tint.unwrap_or_else(|| white(1.0));
        Rgba { a: alpha, ..base }
    }

    fn levels(&self) -> (f32, f32, f32, f32) {
        if self.tint.is_some() {
            TINT
        } else if self.active {
            ACTIVE
        } else {
            NEUTRAL
        }
    }

    fn layer(&self) -> Div {
        div().absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)).bottom(px(0.0)).rounded(px(self.radius))
    }
}

impl gpui::IntoElement for RaisedEdge {
    type Element = Div;

    /// One element with a raised border: GPUI's shader (`BorderStyle::Raised`) fades the ring from the top
    /// edge (this colour's alpha) over the sides to the bottom, so the edge flows around rounded corners.
    fn into_element(self) -> Div {
        if !Theme::is_dark() {
            // A light theme cannot show a white edge: draw the plain border the web theme has.
            return self.layer().border_1().border_color(alpha(Theme::border_default(), if self.ghost { 0.0 } else { 0.7 }));
        }
        let (mut top, _, mut top_hover, _) = self.levels();
        if self.ghost {
            (top, top_hover) = (0.0, GHOST.0);
        }
        let mut edge = self.layer().border_1().border_color(self.colour(top)).border_raised();
        if let Some(group) = self.hover_group.clone() {
            let colour = self.colour(top_hover);
            edge = edge.group_hover(group, move |style| style.border_color(colour));
        }
        edge
    }
}

/// The fill of a tag, chip or icon tile that sits on a raised card. `surface_overlay` is the card's own colour family, so
/// it disappears on the card's gradient; a white tint stays visible on any card.
pub fn chip_bg() -> Rgba {
    if Theme::is_dark() {
        white(0.09)
    } else {
        alpha(Theme::surface_overlay(), 0.7)
    }
}
