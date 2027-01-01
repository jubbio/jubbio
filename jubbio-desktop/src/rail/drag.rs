//! Pointer and keyboard sorting for both orientations of SortableServerList.
//! The gesture belongs to the window: the pressed tile can disappear when its folder closes.
use super::*;
use gpui::{canvas, Bounds, KeyDownEvent, MouseDownEvent, MouseMoveEvent, MouseUpEvent};
use std::{cell::Cell, collections::VecDeque, rc::Rc};

#[cfg(debug_assertions)]
mod bench;
mod order;

// SortableServerList scales the entire rounded 44px tile, including its corners.
const DRAG_SCALE: f32 = 1.05;
const DRAG_RADIUS: f32 = 12. * DRAG_SCALE;

fn drag_avatar(image: impl Into<gpui::ImageSource>) -> gpui::Img {
    // GPUI clips child images to a rectangle even when their parent has rounded corners.
    img(image)
        .size_full()
        .object_fit(ObjectFit::Cover)
        .rounded(px(DRAG_RADIUS))
}

fn dim_regions(
    viewport: Bounds<Pixels>,
    rail: Bounds<Pixels>,
    horizontal: bool,
    panel: Option<Bounds<Pixels>>,
) -> [Bounds<Pixels>; 3] {
    let rail = rail.intersect(&viewport);
    // The horizontal scroll area sits inside the full-width bottom navigation bar.
    let right = if horizontal { viewport.right() } else { rail.right() };
    // The floating profile / voice panel can span both the rail and the sidebar.
    let bottom = if horizontal {
        viewport.bottom()
    } else {
        panel
            .filter(|p| p.intersects(&rail))
            .map_or(rail.bottom(), |p| p.top().max(rail.top()))
    };
    [
        Bounds::from_corners(viewport.origin, gpui::point(viewport.right(), rail.top())),
        Bounds::from_corners(gpui::point(right, rail.top()), gpui::point(viewport.right(), bottom)),
        Bounds::from_corners(gpui::point(viewport.left(), bottom), viewport.bottom_right()),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Before,
    After,
    Into,
    Group,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Target {
    id: String,
    mode: Mode,
}

struct Edit {
    id: String,
    target: Target,
}

#[derive(Clone)]
struct Source {
    id: String,
    folder: bool,
    parent: Option<String>,
}

struct Slot {
    source: Source,
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

struct Gesture {
    source: Source,
    origin: Point<Pixels>,
    current: Point<Pixels>,
    grab: Point<Pixels>,
    active: bool,
    keyboard: bool,
    target: Option<Target>,
}

#[derive(Default)]
pub(crate) struct RailDrag {
    horizontal: bool,
    slots: Vec<Slot>,
    gesture: Option<Gesture>,
    pending: VecDeque<Edit>,
}

fn mode(source: &Source, folder: bool, fraction: f32) -> Mode {
    if !source.folder && folder && fraction > 0.25 && fraction < 0.75 {
        Mode::Into
    } else if !source.folder && !folder && source.parent.is_none() && fraction > 0.30 && fraction < 0.70 {
        Mode::Group
    } else if fraction < 0.5 {
        Mode::Before
    } else {
        Mode::After
    }
}

impl RailDrag {
    pub(crate) fn cancel(&mut self) -> bool {
        self.gesture.take().is_some()
    }

    pub(crate) fn active(&self) -> bool {
        self.gesture.as_ref().is_some_and(|d| d.active)
    }

    pub(super) fn moving(&self, id: &str) -> bool {
        self.gesture.as_ref().is_some_and(|d| d.active && d.source.id == id)
    }

    pub(super) fn begin_layout(&mut self, horizontal: bool) -> Option<Target> {
        if self.horizontal != horizontal {
            self.cancel();
        }
        self.horizontal = horizontal;
        self.slots.clear();
        self.gesture.as_ref()?.target.clone()
    }

    pub(super) fn sortable(
        &mut self,
        id: &str,
        folder: bool,
        parent: Option<&str>,
        tile: AnyElement,
        cx: &Context<HomeView>,
    ) -> AnyElement {
        let source = Source {
            id: id.to_owned(),
            folder,
            parent: parent.map(str::to_owned),
        };
        let bounds = Rc::new(Cell::new(Bounds::default()));
        self.slots.push(Slot {
            source: source.clone(),
            bounds: bounds.clone(),
        });
        if self.moving(id) {
            return div()
                .flex_none()
                .size(px(44.))
                .rounded(px(12.))
                .border_2()
                .border_dashed()
                .border_color(Theme::border_default())
                .bg(crate::theme::alpha(Theme::surface_inset(), 0.5))
                .into_any_element();
        }
        let keyboard = source.clone();
        let pointer_bounds = bounds.clone();
        let keyboard_bounds = bounds.clone();
        div()
            .id(ElementId::Name(format!("rail-sort-{id}").into()))
            .relative()
            .flex_none()
            .tab_index(0)
            .rounded(px(12.))
            .focus(|style| style.bg(crate::theme::alpha(Theme::accent_primary(), 0.2)))
            .child(tile)
            .child(
                canvas(move |rect, _, _| bounds.set(rect), |_, _, _, _| ())
                    .absolute()
                    .inset_0(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event: &MouseDownEvent, _, _| {
                    if !view.startup_shell() {
                        view.rail_drag
                            .press(source.clone(), pointer_bounds.get(), event.position, false);
                    }
                }),
            )
            .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                if matches!(event.keystroke.key.as_str(), "space" | "enter") && !event.is_held && !view.startup_shell()
                {
                    let rect = keyboard_bounds.get();
                    view.rail_drag.press(keyboard.clone(), rect, rect.center(), true);
                    window.focus(&view.focus_handle);
                    view.activate_rail_drag(cx);
                    cx.stop_propagation();
                }
            }))
            .into_any_element()
    }

    fn press(&mut self, source: Source, bounds: Bounds<Pixels>, origin: Point<Pixels>, keyboard: bool) {
        self.gesture = Some(Gesture {
            source,
            origin,
            current: origin,
            grab: origin - bounds.center(),
            active: false,
            keyboard,
            target: None,
        });
    }

    fn axis(&self, p: Point<Pixels>) -> f32 {
        f32::from(if self.horizontal { p.x } else { p.y })
    }

    fn target_at(&self, position: Point<Pixels>) -> Option<Target> {
        let drag = self.gesture.as_ref()?;
        let pos = self.axis(position);
        let mut closest = f32::INFINITY;
        let mut target = None;
        let mut slots = self.slots.iter().peekable();
        while let Some(slot) = slots.next() {
            let mut rect = slot.bounds.get();
            // Expanded folders move as one item. A member is a source, never a top-level neighbour.
            while let Some(child) = slots.next_if(|s| s.source.parent.as_deref() == Some(&slot.source.id)) {
                let bounds = child.bounds.get();
                if drag.source.parent.is_some()
                    && child.source.id != drag.source.id
                    && pos >= self.axis(bounds.origin)
                    && pos <= self.axis(bounds.bottom_right())
                {
                    return None;
                }
                rect = rect.union(&bounds);
            }
            if slot.source.id == drag.source.id {
                continue;
            }
            let start = self.axis(rect.origin);
            let length = self.axis(rect.bottom_right()) - start;
            if length <= 0. {
                continue;
            }
            let distance = (pos - start - length / 2.).abs();
            if distance < closest {
                closest = distance;
                target = Some(Target {
                    id: slot.source.id.clone(),
                    mode: mode(&drag.source, slot.source.folder, (pos - start) / length),
                });
            }
        }
        target
    }

    fn track(&mut self, position: Point<Pixels>) -> bool {
        let target = self.target_at(position);
        if let Some(drag) = self.gesture.as_mut() {
            drag.current = position;
            if drag.target != target {
                drag.target = target;
                return true;
            }
        }
        false
    }
}

impl HomeView {
    pub(crate) fn refresh_rail(&self, cx: &mut Context<Self>) {
        if let Some(panes) = &self.panes {
            panes.invalidate_rail(cx);
        }
        cx.notify();
    }

    fn activate_rail_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = &mut self.rail_drag.gesture else {
            return;
        };
        drag.active = true;
        if let Some(parent) = drag.source.parent.clone().filter(|id| self.expanded.contains(id)) {
            self.toggle_folder(&parent, cx);
        }
        self.refresh_rail(cx);
    }

    fn rail_pointer_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(drag) = &self.rail_drag.gesture else { return };
        if drag.keyboard {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            self.rail_drag.cancel();
            self.refresh_rail(cx);
            return;
        }
        if !drag.active {
            if (event.position - drag.origin).magnitude() <= 8. {
                return;
            }
            self.activate_rail_drag(cx);
        }
        cx.stop_propagation();
        if self.rail_drag.track(event.position) {
            self.refresh_rail(cx);
        } else {
            cx.notify();
        }
    }

    fn finish_rail_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.rail_drag.gesture.take() else {
            return;
        };
        if !drag.active {
            return;
        }
        if let Some(target) = drag.target {
            self.queue_rail_edit(
                Edit {
                    id: drag.source.id,
                    target,
                },
                cx,
            );
        }
        cx.stop_propagation();
        self.refresh_rail(cx);
    }

    pub(crate) fn rail_drag_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(drag) = &self.rail_drag.gesture else {
            return false;
        };
        let key = event.keystroke.key.as_str();
        if key == "escape" {
            self.rail_drag.cancel();
            self.refresh_rail(cx);
            return true;
        }
        if !drag.keyboard {
            return false;
        }
        if matches!(key, "space" | "enter" | "tab") {
            if !event.is_held {
                self.finish_rail_drag(cx);
            }
            return true;
        }
        let horizontal = self.rail_drag.horizontal;
        let forward = match (horizontal, key) {
            (false, "down") | (true, "right") => true,
            (false, "up") | (true, "left") => false,
            _ => return true,
        };
        let items: Vec<_> = self
            .rail_drag
            .slots
            .iter()
            .filter(|s| s.source.parent.is_none())
            .collect();
        let anchor = drag.source.parent.as_ref().unwrap_or(&drag.source.id);
        let Some(start) = items.iter().position(|s| s.source.id == *anchor) else {
            return true;
        };
        let current = drag
            .target
            .as_ref()
            .and_then(|t| items.iter().position(|s| s.source.id == t.id))
            .unwrap_or(start);
        let at = if forward {
            current + 1
        } else {
            current.saturating_sub(1)
        };
        let Some(slot) = items.get(at) else { return true };
        let target = (slot.source.id != drag.source.id).then(|| Target {
            id: slot.source.id.clone(),
            mode: if at > start { Mode::After } else { Mode::Before },
        });
        let center = slot.bounds.get().center();
        let drag = self.rail_drag.gesture.as_mut().unwrap();
        drag.target = target;
        drag.current = if at == start { drag.origin } else { center };
        window.focus(&self.focus_handle);
        self.refresh_rail(cx);
        true
    }

    /// Capture even when a drop is over a different view, or the source has been replaced.
    pub(crate) fn rail_drag_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let entity = cx.weak_entity();
        let listener = canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                let moves = entity.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == gpui::DispatchPhase::Capture {
                        let _ = moves.update(cx, |view, cx| view.rail_pointer_move(event, cx));
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase != gpui::DispatchPhase::Capture || event.button != MouseButton::Left {
                        return;
                    }
                    let _ = entity.update(cx, |view, cx| {
                        let Some(drag) = &view.rail_drag.gesture else { return };
                        if drag.keyboard {
                            return;
                        }
                        if drag.active {
                            if !Bounds::new(Point::default(), window.viewport_size()).contains(&event.position) {
                                view.rail_drag.cancel();
                                view.refresh_rail(cx);
                                return;
                            }
                            if event.position != drag.current {
                                view.rail_drag.track(event.position);
                            }
                        }
                        view.finish_rail_drag(cx);
                    });
                });
            },
        )
        .absolute()
        .size_0();
        let Some(drag) = self.rail_drag.gesture.as_ref().filter(|d| d.active) else {
            return listener.into_any_element();
        };
        let id = &drag.source.id;
        let at = drag.current - drag.grab;
        let side = px(44. * DRAG_SCALE);
        let ghost = div()
            .debug_selector(|| "rail-drag-ghost".into())
            .absolute()
            .left(at.x - side / 2.)
            .top(at.y - side / 2.)
            .size(side)
            .opacity(0.9)
            .rounded(px(DRAG_RADIUS))
            .shadow_lg()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .bg(Theme::surface_inset())
            .text_color(Theme::text_primary());
        let ghost = if drag.source.folder {
            let Some(folder) = self.stores.guild_folders.get(id) else {
                self.rail_drag.cancel();
                return listener.into_any_element();
            };
            let color = folder["color"]
                .as_i64()
                .filter(|v| *v != 0)
                .map_or(0x374151, |v| v as u32);
            ghost.bg(gpui::rgb(color)).child(crate::ui::icon(
                "icons/lucide-folder-plus.svg",
                20.,
                Theme::text_primary(),
            ))
        } else {
            let Some(guild) = self.display_guilds().iter().find(|g| g.id == *id) else {
                self.rail_drag.cancel();
                return listener.into_any_element();
            };
            let initials: String = guild
                .name
                .split_whitespace()
                .filter_map(|word| word.chars().next())
                .take(2)
                .collect();
            let avatar = guild.avatar_url.clone();
            if let Some(image) = avatar.as_deref().and_then(|url| self.images.get(url, 44, cx)) {
                ghost.child(drag_avatar(image))
            } else {
                ghost
                    .text_size(px(12.))
                    .font_weight(FontWeight::BOLD)
                    .child(initials.to_uppercase())
            }
        };
        self.rail_auto_scroll(window, cx);
        let scroll = self.rail_scroll.clone();
        let horizontal = self.rail_drag.horizontal;
        let backdrop = canvas(
            |_, _, _| (),
            move |viewport, _, window, _| {
                // Read the current frame's layout after prepaint, including any window resize.
                let panel = crate::ui::anchor::bounds("sidebar-user-panel");
                for area in dim_regions(viewport, scroll.bounds(), horizontal, panel) {
                    if !area.is_empty() {
                        window.paint_quad(gpui::fill(area, gpui::black().opacity(0.22)));
                    }
                }
            },
        )
        .absolute()
        .inset_0();
        div()
            .absolute()
            .inset_0()
            .occlude()
            .cursor(gpui::CursorStyle::ClosedHand)
            .child(listener)
            .child(backdrop)
            .child(ghost)
            .into_any_element()
    }

    fn rail_auto_scroll(&self, window: &Window, cx: &Context<Self>) {
        let Some(drag) = &self.rail_drag.gesture else { return };
        let bounds = self.rail_scroll.bounds();
        let cursor = self.rail_drag.axis(drag.current);
        let start = self.rail_drag.axis(bounds.origin);
        let end = self.rail_drag.axis(bounds.bottom_right());
        let velocity = (cursor - end + 32.).max(0.) - (start + 32. - cursor).max(0.);
        if velocity == 0. {
            return;
        }
        let horizontal = self.rail_drag.horizontal;
        let max = self.rail_scroll.max_offset();
        let mut offset = self.rail_scroll.offset();
        let (value, limit) = if horizontal {
            (&mut offset.x, max.width)
        } else {
            (&mut offset.y, max.height)
        };
        let next = (*value - px(velocity.clamp(-32., 32.) * 0.32)).clamp(-limit, px(0.));
        if *value == next {
            return;
        }
        let change = next - *value;
        *value = next;
        let entity = cx.weak_entity();
        window.on_next_frame(move |_, cx| {
            let _ = entity.update(cx, |view, cx| {
                let Some(drag) = view.rail_drag.gesture.as_mut().filter(|d| d.active) else {
                    return;
                };
                let delta = if horizontal {
                    gpui::point(change, px(0.))
                } else {
                    gpui::point(px(0.), change)
                };
                if drag.keyboard {
                    drag.current = drag.current + delta;
                } else {
                    // The measured slots still refer to the preceding frame.
                    let position = drag.current - delta;
                    let target = view.rail_drag.target_at(position);
                    if let Some(drag) = &mut view.rail_drag.gesture {
                        drag.target = target;
                    }
                }
                view.rail_scroll.set_offset(offset);
                view.refresh_rail(cx);
            });
        });
    }
}

pub(super) fn push_item(
    out: &mut Vec<AnyElement>,
    tile: AnyElement,
    id: &str,
    target: Option<&Target>,
    horizontal: bool,
) {
    let Some(target) = target.filter(|t| t.id == id) else {
        out.push(tile);
        return;
    };
    let accent = Theme::accent_primary();
    let marker = || {
        let line = div()
            .flex_none()
            .rounded_full()
            .bg(accent)
            .shadow(vec![gpui::BoxShadow {
                color: accent.into(),
                offset: Point::default(),
                blur_radius: px(8.),
                spread_radius: px(0.),
            }]);
        if horizontal {
            line.w(px(4.)).h(px(40.))
        } else {
            line.w(px(40.)).h(px(4.))
        }
        .into_any_element()
    };
    match target.mode {
        Mode::Before => {
            out.push(marker());
            out.push(tile);
        }
        Mode::After => {
            out.push(tile);
            out.push(marker());
        }
        Mode::Into | Mode::Group => {
            let overlay = div()
                .absolute()
                .rounded(px(12.))
                .border_2()
                .border_dashed()
                .border_color(accent)
                .bg(crate::theme::alpha(accent, 0.25))
                .flex()
                .items_center()
                .justify_center();
            let x = px(if target.mode == Mode::Group { 14. } else { 4. });
            let overlay = if horizontal {
                overlay.left_0().right_0().top(px(10.)).bottom(px(10.))
            } else {
                overlay.top_0().bottom_0().left(x).right(x)
            };
            out.push(
                div()
                    .relative()
                    .flex_none()
                    .child(tile)
                    .child(overlay.when(target.mode == Mode::Group, |d| {
                        d.child(crate::ui::icon("icons/lucide-folder-plus.svg", 20., accent))
                    }))
                    .into_any_element(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_image_has_the_scaled_server_corner_radius() {
        let mut avatar = drag_avatar("avatar.png".to_owned());
        let corners = &avatar.style().corner_radii;
        for radius in [
            corners.top_left,
            corners.top_right,
            corners.bottom_left,
            corners.bottom_right,
        ] {
            assert_eq!(radius, Some(px(12. * 1.05).into()));
        }
    }

    #[test]
    fn dimming_excludes_navigation_and_covers_the_floating_panel_once() {
        let rect = |x, y, w, h| Bounds::new(gpui::point(px(x), px(y)), gpui::size(px(w), px(h)));
        let viewport = rect(0., 0., 1200., 800.);
        let panel = rect(12., 712., 300., 72.);
        for (horizontal, rail, expected) in [
            (
                false,
                rect(0., 32., 72., 768.),
                vec![
                    rect(0., 0., 1200., 32.),
                    rect(72., 32., 1128., 680.),
                    rect(0., 712., 1200., 88.),
                ],
            ),
            (true, rect(340., 736., 520., 64.), vec![rect(0., 0., 1200., 736.)]),
        ] {
            let areas = dim_regions(viewport, rail, horizontal, Some(panel));
            assert_eq!(
                areas.into_iter().filter(|b| !b.is_empty()).collect::<Vec<_>>(),
                expected
            );
        }
    }

    #[gpui::test]
    fn hovering_tied_folders_keeps_the_same_folder_under_the_pointer(cx: &mut gpui::TestAppContext) {
        cx.update(jubbio_ui::init);
        let (view, visual) = cx.add_window_view(|_, cx| {
            let mut view = HomeView::create(cx, false);
            view.bench_start("rail".into(), cx);
            view.expanded.clear();
            view.stores.guild_folders.get_mut("91").unwrap()["position"] = serde_json::json!("a025");
            view.bench = None;
            view
        });
        visual.simulate_resize(gpui::size(px(1280.), px(900.)));
        visual.update(|window, cx| window.draw(cx).clear());
        let pointer = view.update(visual, |view, _| view.rail_drag.slots[2].bounds.get().center());
        visual.simulate_mouse_move(pointer, None, Default::default());

        let mut hovered = Vec::new();
        for _ in 0..32 {
            view.update(visual, |view, cx| view.refresh_rail(cx));
            visual.update(|window, cx| window.draw(cx).clear());
            view.update(visual, |view, _| {
                let slot = view
                    .rail_drag
                    .slots
                    .iter()
                    .find(|s| s.bounds.get().contains(&pointer))
                    .unwrap();
                assert!(slot.source.folder);
                hovered.push(slot.source.id.clone());
            });
        }
        assert!(hovered.iter().all(|id| id == "90"), "hovered folders: {hovered:?}");
    }

    #[gpui::test]
    fn pointer_threshold_and_escape_do_not_navigate_or_save(cx: &mut gpui::TestAppContext) {
        cx.update(jubbio_ui::init);
        let (view, visual) = cx.add_window_view(|_, cx| {
            let mut view = HomeView::create(cx, false);
            view.bench_start("rail".into(), cx);
            crate::media::seed_test_image("rail-avatar.png", Some((44, 44)), cx);
            view.data_mut().unwrap().guilds[0].avatar_url = Some("rail-avatar.png".into());
            view.bench = None;
            view
        });
        visual.simulate_resize(gpui::size(px(1280.), px(900.)));
        visual.update(|window, cx| window.draw(cx).clear());
        let (start, edge, to) = view.update(visual, |view, _| {
            let rail = &view.rail_drag;
            let start = rail.slots[0].bounds.get().center();
            let offset = if rail.horizontal {
                gpui::point(px(8.), px(0.))
            } else {
                gpui::point(px(0.), px(8.))
            };
            (start, start + offset, rail.slots[1].bounds.get().center())
        });
        visual.simulate_mouse_down(start, MouseButton::Left, Default::default());
        visual.simulate_mouse_move(edge, MouseButton::Left, Default::default());
        assert!(visual.debug_bounds("rail-drag-ghost").is_none());
        view.update(visual, |view, _| {
            assert!(view.rail_drag.gesture.is_some());
            assert!(!view.rail_drag.active());
        });
        visual.simulate_mouse_move(to, MouseButton::Left, Default::default());
        visual.update(|window, cx| window.draw(cx).clear());
        assert!(visual.debug_bounds("rail-drag-ghost").is_some());
        view.update(visual, |view, _| {
            assert!(view.rail_drag.active());
            assert_eq!(
                view.rail_drag.gesture.as_ref().unwrap().target,
                Some(Target {
                    id: "2".into(),
                    mode: Mode::Group
                })
            );
        });
        visual.simulate_keystrokes("escape");
        visual.simulate_mouse_up(to, MouseButton::Left, Default::default());
        visual.update(|window, cx| window.draw(cx).clear());
        view.update(visual, |view, _| {
            assert_eq!(view.rail_drag.slots[0].bounds.get().center(), start);
            assert!(view.rail_drag.gesture.is_none());
            assert!(view.rail_drag.pending.is_empty());
            assert!(view.selected.is_none());
            assert_eq!(view.stores.guild_folders.len(), 2);
        });

        // A stale drag overlay would still occlude the original tile after cancellation.
        visual.simulate_mouse_down(start, MouseButton::Left, Default::default());
        visual.simulate_mouse_move(to, MouseButton::Left, Default::default());
        view.update(visual, |view, _| {
            let gesture = view.rail_drag.gesture.as_ref().unwrap();
            assert!(gesture.active);
            assert_eq!(gesture.source.id, "1");
        });
        visual.simulate_keystrokes("escape");
        visual.simulate_mouse_up(to, MouseButton::Left, Default::default());
    }

    #[test]
    fn web_drop_zones_exclude_boundaries_and_nested_folders() {
        let mut source = Source {
            id: "a".into(),
            folder: false,
            parent: None,
        };
        for (folder, start, end, mid) in [(false, 0.30, 0.70, Mode::Group), (true, 0.25, 0.75, Mode::Into)] {
            assert_eq!(mode(&source, folder, start), Mode::Before);
            assert_eq!(mode(&source, folder, start + 0.001), mid);
            assert_eq!(mode(&source, folder, end - 0.001), mid);
            assert_eq!(mode(&source, folder, end), Mode::After);
        }
        source.parent = Some("f".into());
        assert_eq!(mode(&source, false, 0.5), Mode::After);
        assert_eq!(mode(&source, true, 0.5), Mode::Into);
        source.folder = true;
        source.parent = None;
        assert_eq!(mode(&source, false, 0.4), Mode::Before);
        assert_eq!(mode(&source, true, 0.5), Mode::After);
    }
}
