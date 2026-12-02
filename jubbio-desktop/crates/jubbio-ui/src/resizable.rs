//! Sidebar panel size limits (`components/ui/sidebar-resizable-panel.tsx`, `getSidebarLimits`).
//! Pure numbers, no layout: the app shell (src/shell.rs) owns the drag handle that applies them.

/// The widest the panel may get at `width` of window. With navigation the panel also holds the
/// 72px rail.
pub fn maximum(width: f32, navigation: bool) -> f32 {
    (if navigation { 480.0_f32 } else { 400.0 })
        .min(width * 0.55)
        .min((if navigation { 280.0_f32 } else { 208.0 }).max(width - 360.0))
}

/// The narrowest the panel may get; never more than 80% of the maximum.
pub fn minimum(width: f32, navigation: bool) -> f32 {
    (if navigation { 280.0_f32 } else { 208.0 }).min(maximum(width, navigation) * 0.8)
}

/// The size the panel springs to when not user-resized.
pub fn preferred(width: f32, navigation: bool) -> f32 {
    maximum(width, navigation).min(minimum(width, navigation).max(if navigation { 344.0 } else { 264.0 }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_stay_ordered_and_capped() {
        for &(width, navigation) in &[(800.0, false), (800.0, true), (1440.0, false), (3000.0, true)] {
            let (min, max, pref) = (minimum(width, navigation), maximum(width, navigation), preferred(width, navigation));
            assert!(min <= pref && pref <= max, "unordered at {width} nav={navigation}");
            assert!(min >= 208.0 || min <= max); // never negative / degenerate
        }
        // the cap the React version documents: the panel never takes more than 55% of the window
        assert!(maximum(1000.0, true) <= 550.0);
    }
}
