//! The sections a tab lists under itself in the navigation (`sub_items`): which one is active follows the scroll
//! position, and a click scrolls to it. Both are the panel's own business — every settings panel (user, server,
//! channel, category) gets them by listing `sub_items` on a tab and marking each section with [`section_anchor`].
use super::*;
use gpui::IntoElement;

fn key(id: &str) -> String {
    format!("setting-section-{id}")
}

/// Marks the top of the section `id` of a tab's `sub_items`. Put it inside the section's own container (which must be
/// `.relative()`): it records where that container is, and nothing is drawn.
pub fn section_anchor(id: &'static str) -> impl IntoElement {
    crate::anchor::surface_probe(key(id))
}

impl<T: 'static> SettingPanelLayout<T> {
    /// The last section of the active tab whose top passed 30% of the viewport (the first one before any did); at the
    /// very bottom the last section wins, even when it is too short to reach that line.
    pub(super) fn scroll_spy(&self) -> Option<&'static str> {
        let tab = self.tabs.iter().find(|tab| tab.id == self.active)?;
        if tab.sub_items.is_empty() {
            return None;
        }
        let viewport = self.content_scroll.bounds();
        let threshold = f32::from(viewport.origin.y) + f32::from(viewport.size.height) * 0.3;
        let mut closest = None;
        let mut last_seen = None;
        for (id, _) in &tab.sub_items {
            if let Some(bounds) = crate::anchor::bounds(&key(id)) {
                last_seen = Some(*id);
                if f32::from(bounds.origin.y) <= threshold {
                    closest = Some(*id);
                }
            }
        }
        let at_bottom = {
            let max = f32::from(self.content_scroll.max_offset().height);
            max > 0.0 && -f32::from(self.content_scroll.offset().y) >= max - 2.0
        };
        if at_bottom {
            closest = last_seen.or(closest);
        }
        closest.or(Some(tab.sub_items[0].0))
    }
}

/// Scrolls the page so the section sits 16px below the top of the viewport.
pub(super) fn scroll_to_section(scroll: &ScrollHandle, id: &str) {
    let Some(bounds) = crate::anchor::bounds(&key(id)) else { return };
    let delta = f32::from(bounds.origin.y) - f32::from(scroll.bounds().origin.y) - 16.0;
    let top = (-f32::from(scroll.offset().y) + delta).max(0.0);
    scroll.set_offset(point(px(0.0), px(-top)));
}
