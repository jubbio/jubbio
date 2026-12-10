//! One surface for every form control (`Input`, `Textarea`, `Select` trigger): the same radius, background,
//! border and focus ring, so a field next to a select or a textarea reads as one family.
use crate::style::ring;
use crate::theme::{alpha, radius, Theme, ThemeKind};
use gpui::{Div, Rgba, Styled};

/// The fill of a field. The dark_v2 base is slate-950, where slate-700 at 30 % reads almost white, so that theme
/// uses the overlay tint; the other themes use the inset tint.
pub fn field_background(focused: bool, hovered: bool) -> Rgba {
    let strong = focused || hovered;
    if Theme::kind() == ThemeKind::DarkV2 {
        alpha(Theme::surface_overlay(), if focused { 0.70 } else if strong { 0.60 } else { 0.50 })
    } else {
        alpha(Theme::surface_inset(), if focused { 0.40 } else if strong { 0.35 } else { 0.30 })
    }
}

/// The 1px border and, when focused, the offset ring with the accent ring (`ring-2 ring-accent-primary/25
/// ring-offset-1`); invalid fields use the destructive colour for both.
pub fn field_rings(focused: bool, invalid: bool) -> Vec<Div> {
    let accent = if invalid { Theme::destructive() } else { Theme::accent_primary() };
    if focused {
        vec![
            ring(1.0, 0.0, radius::LG, Theme::surface_raised()),
            ring(2.0, 1.0, radius::LG, alpha(accent, 0.25)),
            // the thin line under the ring keeps the edge defined
            ring(1.0, 0.0, radius::LG, alpha(accent, 0.55)),
        ]
    } else {
        // Drawn inside the box, not as an outside ring: a parent that clips to its own bounds (settings pages)
        // would cut an outside ring's left/top edge off and leave only the bright corner arc.
        let colour = if invalid { Theme::destructive() } else { alpha(Theme::border_strong(), 0.65) };
        vec![gpui::div().absolute().top_0().left_0().right_0().bottom_0().rounded(gpui::px(radius::LG)).border_1().border_color(colour)]
    }
}
