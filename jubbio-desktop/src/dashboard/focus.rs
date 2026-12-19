//! The focus widget's memory (`FocusWidget.tsx`): the length of each round (`jubbio.dashboard.focus.durations`) and how many
//! focus rounds were done today (`jubbio.dashboard.focus`, reset every day), kept next to the other local preferences.
use gpui::{AnyElement, Rgba, SharedString, div, prelude::*, px};

pub const DEFAULT_DURATIONS: [u64; 3] = [25, 5, 15];

pub struct Saved {
    pub durations: [u64; 3],
    pub sessions: u32,
}

fn path() -> Option<std::path::PathBuf> {
    Some(crate::platform::prefs_dir()?.join("dashboard-focus.json"))
}

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// `clampMinutes`
fn clamp(minutes: u64) -> u64 {
    minutes.clamp(1, 180)
}

pub fn load() -> Saved {
    let value = path()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
    let Some(value) = value else {
        return Saved {
            durations: DEFAULT_DURATIONS,
            sessions: 0,
        };
    };
    let minutes = |index: usize| {
        value["durations"][index]
            .as_u64()
            .map_or(DEFAULT_DURATIONS[index], clamp)
    };
    let sessions = if value["day"].as_str() == Some(today().as_str()) {
        value["sessions"].as_u64().unwrap_or(0) as u32
    } else {
        0
    };
    Saved {
        durations: [minutes(0), minutes(1), minutes(2)],
        sessions,
    }
}

pub fn save(durations: [u64; 3], sessions: u32) {
    let Some(path) = path() else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let body = serde_json::json!({ "durations": durations, "sessions": sessions, "day": today() });
    let _ = std::fs::write(path, body.to_string());
}

/// `FocusHeaderInfo`: four dots toward the long break and today's count, on a pill.
pub fn header(sessions: u32, ink: Rgba, accent: Rgba, overlay: Rgba) -> AnyElement {
    let filled = if sessions > 0 && sessions % 4 == 0 {
        4
    } else {
        sessions % 4
    };
    let mut dots = div().flex().items_center().gap(px(4.0));
    for index in 0..4u32 {
        let on = index < filled;
        dots =
            dots.child(
                div()
                    .size(px(7.0))
                    .rounded_full()
                    .bg(if on { accent } else { crate::theme::alpha(ink, 0.35) }),
            );
    }
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(10.0))
        .px(px(11.0))
        .py(px(5.0))
        .rounded_full()
        .bg(overlay)
        .text_color(ink)
        .line_height(px(18.0))
        .text_size(px(12.0))
        .child(dots)
        .child(
            div()
                .min_w(px(10.0))
                .text_right()
                .font(crate::theme::inter(gpui::FontWeight::SEMIBOLD))
                .child(SharedString::from(sessions.to_string())),
        )
        .into_any_element()
}

/// `TodosHeaderInfo`: a small ring that fills with the done todos, then "done / total", on a pill.
pub fn todos_header(done: usize, total: usize, ink: Rgba, accent: Rgba, overlay: Rgba) -> AnyElement {
    let progress = if total == 0 { 0.0 } else { done as f32 / total as f32 };
    let ring = gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            use gpui::{PathBuilder, point};
            let center = bounds.center();
            // r=7 of a 18 box, 2.4 wide, from 12 o'clock clockwise
            let radius = 7.0_f32;
            let mut arc = |degrees: f32, color: Rgba| {
                let mut path = PathBuilder::stroke(px(2.4));
                let start = -std::f32::consts::FRAC_PI_2;
                let at = |angle: f32| point(center.x + px(angle.cos() * radius), center.y + px(angle.sin() * radius));
                let steps = (degrees / 8.0).ceil().max(1.0) as usize;
                path.move_to(at(start));
                for step in 1..=steps {
                    path.line_to(at(start + (degrees * step as f32 / steps as f32).to_radians()));
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            };
            arc(359.9, crate::theme::alpha(ink, 0.25));
            if progress > 0.0 {
                arc((progress * 359.9).max(1.0), accent);
            }
        },
    )
    .absolute()
    .inset_0();
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.0))
        .pl(px(8.0))
        .pr(px(11.0))
        .py(px(5.0))
        .rounded_full()
        .bg(overlay)
        .text_color(ink)
        .line_height(px(18.0))
        .text_size(px(12.0))
        .child(div().relative().size(px(18.0)).child(ring))
        .child(
            div()
                .font(crate::theme::inter(gpui::FontWeight::SEMIBOLD))
                .child(SharedString::from(done.to_string())),
        )
        .child(SharedString::from(format!("/ {total}")))
        .into_any_element()
}

/// Container units refer to the focus body, excluding header, padding and border.
pub(super) fn ring_size(width: f32, height: f32, compact: bool, running: bool) -> f32 {
    let inside = width - 42.;
    let available = height - if compact { 74. } else { 86. };
    if running {
        (inside * 0.8).min(inside - 132.).min(available - 134.).clamp(98., 340.)
    } else {
        (inside * 0.46)
            .min(inside - 132.)
            .min(available - 170.)
            .clamp(84., 220.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashboard_focus_matches_body_container_units() {
        assert_eq!(ring_size(397., 370., false, false), 114.);
        assert_eq!(ring_size(397., 370., false, true), 150.);
        assert_eq!(ring_size(397., 280., true, false), 84.);
        assert_eq!(ring_size(397., 280., true, true), 98.);
        assert_eq!(ring_size(270., 460., false, false), 96.);
    }

    #[test]
    fn lengths_stay_between_one_and_a_hundred_eighty_minutes() {
        assert_eq!(clamp(0), 1);
        assert_eq!(clamp(25), 25);
        assert_eq!(clamp(999), 180);
    }
}
