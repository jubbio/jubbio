//! Layout and style shorthands for the patterns every view repeats.
use crate::theme::inter;
use gpui::{div, point, px, BoxShadow, Div, FontWeight, Hsla, Styled};

/// `flex items-center` row.
pub fn h_flex() -> Div {
    div().flex().flex_row().items_center()
}

/// `flex flex-col` column.
pub fn v_flex() -> Div {
    div().flex().flex_col()
}

/// GPUI's shadow shader integrates over `±3 * blur`, so a shadow with a blur of exactly 0 paints
/// nothing. CSS shadows without blur (rings, key caps) use this hairline blur instead.
const HARD_EDGE: f32 = 0.5;

/// Tailwind's `ring-<width>` (1 to 3) with `ring-offset-<offset>`: an outline around the parent that
/// takes no layout space. Add it as a child of a `relative()` element whose corner radius is `radius`.
///
/// It is an overlay rather than a shadow because GPUI fills the whole shadow rectangle, which would
/// tint a translucent element from behind (CSS clips a box shadow to the outside of the box).
pub fn ring(width: f32, offset: f32, radius: f32, color: impl Into<Hsla>) -> Div {
    let out = px(-(width + offset));
    let outline = div()
        .absolute()
        .top(out)
        .left(out)
        .right(out)
        .bottom(out)
        .rounded(px(radius + width + offset))
        .border_color(color.into());
    match width.round() as i32 {
        1 => outline.border_1(),
        2 => outline.border_2(),
        _ => outline.border_3(),
    }
}

/// A CSS shadow without blur: `0 <offset_y>px 0 <spread>px <color>`.
pub fn hard_shadow(offset_y: f32, spread: f32, color: impl Into<Hsla>) -> BoxShadow {
    BoxShadow {
        color: color.into(),
        offset: point(px(0.0), px(offset_y)),
        blur_radius: px(HARD_EDGE),
        spread_radius: px(spread),
    }
}

/// `shadow-xs`: `0 1px 2px 0 rgb(0 0 0 / 0.05)`.
pub fn shadow_xs() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: gpui::hsla(0.0, 0.0, 0.0, 0.05),
        offset: point(px(0.0), px(1.0)),
        blur_radius: px(2.0),
        spread_radius: px(0.0),
    }]
}

pub trait StyledExt: Styled + Sized {
    /// Inter at `weight`. Use this instead of `font_weight`: on Windows the variable font registers a
    /// family per weight, and `font_weight` alone silently falls back to the system font.
    fn weight(self, weight: FontWeight) -> Self {
        self.font(inter(weight))
    }

    /// `font-normal`
    fn regular(self) -> Self {
        self.weight(FontWeight::NORMAL)
    }

    /// `font-medium`
    fn medium(self) -> Self {
        self.weight(FontWeight::MEDIUM)
    }

    /// `font-semibold`
    fn semibold(self) -> Self {
        self.weight(FontWeight::SEMIBOLD)
    }

    /// `font-bold`
    fn bold(self) -> Self {
        self.weight(FontWeight::BOLD)
    }

    /// Font size in px (`theme::text::*`).
    fn text_px(self, size: f32) -> Self {
        self.text_size(px(size))
    }

    /// Corner radius in px (`theme::radius::*`).
    fn radius(self, radius: f32) -> Self {
        self.rounded(px(radius))
    }
}

impl<T: Styled + Sized> StyledExt for T {}
