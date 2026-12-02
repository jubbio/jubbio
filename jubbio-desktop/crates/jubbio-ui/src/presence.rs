//! `PresenceBadge` (presence_badge.slint): a status dot with a surface-coloured ring, or a phone for
//! users online on mobile.
use crate::theme::{tw, Theme};
use gpui::{div, prelude::*, px, svg, AnyElement, Rgba};

/// Status colour: 1 online, 2 idle, 3 do not disturb, anything else offline.
pub fn status_color(status: i32, offline: Rgba) -> Rgba {
    match status {
        1 => tw::green_500(),
        2 => tw::yellow_500(),
        3 => tw::red_500(),
        _ => offline,
    }
}

/// `size` px badge; `surface` is the colour of what it sits on (the ring and the phone cut-out).
pub fn presence_badge(status: i32, mobile_online: bool, size: f32, dot_border: f32, surface: Rgba) -> AnyElement {
    badge(status, mobile_online, size, dot_border, surface, false)
}

/// Centres the complete phone cut-out in the badge frame, for the profile modal's avatar overlay.
pub fn centered_presence_badge(status: i32, mobile_online: bool, size: f32, dot_border: f32, surface: Rgba) -> AnyElement {
    badge(status, mobile_online, size, dot_border, surface, true)
}

fn badge(status: i32, mobile_online: bool, size: f32, dot_border: f32, surface: Rgba, centered: bool) -> AnyElement {
    // Offline / invisible users get no dot at all.
    if !matches!(status, 1..=3) {
        return div().into_any_element();
    }
    let color = status_color(status, Theme::surface_inset());
    if mobile_online {
        // React's 16px reference: a 9x16 phone with a 3px surface cut-out.
        let unit = size / 16.0;
        return div()
            .relative()
            .size(px(size))
            .flex_none()
            .child(
                div()
                    .absolute()
                    .left(px((size - size * 15.0 / 16.0) / 2.0))
                    .top(px(if centered { -3.0 * unit } else { -6.0 * unit }))
                    .w(px(15.0 * unit))
                    .h(px(size + 6.0 * unit))
                    .rounded(px(3.0 * unit))
                    .bg(surface)
                    .child(
                        svg()
                            .path("icons/presence-mobile.svg")
                            .absolute()
                            .left(px(3.0 * unit))
                            .top(px(3.0 * unit))
                            .w(px(9.0 * unit))
                            .h(px(size))
                            .text_color(color),
                    ),
            )
            .into_any_element();
    }
    div()
        .size(px(size))
        .flex_none()
        .rounded_full()
        .border(px(dot_border))
        .border_color(surface)
        .bg(color)
        .into_any_element()
}
