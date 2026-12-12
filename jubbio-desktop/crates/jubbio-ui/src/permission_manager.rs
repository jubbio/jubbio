//! Controlled permission editor. The caller owns masks, selection, loading and API actions.
use crate::{
    icon,
    theme::{alpha, tw, Theme},
    Button,
};
use gpui::{div, prelude::*, px, AnyElement, Context, ElementId, FontWeight, RenderImage, Rgba, SharedString, Window};
use std::{rc::Rc, sync::Arc};

mod state;
pub use state::PermissionState;

#[derive(Clone)]
pub struct PermissionTarget {
    pub id: String,
    pub name: String,
    pub role: bool,
    pub username: Option<String>,
    pub avatar: Option<Arc<RenderImage>>,
    pub color: Rgba,
    pub owner: bool,
    pub primary: bool,
    pub removable: bool,
    pub allow: u64,
    pub deny: u64,
}

pub struct PermissionRow {
    pub bit: u64,
    pub label: String,
    pub description: String,
}

pub struct PermissionGroup {
    pub id: &'static str,
    pub label: String,
    pub description: String,
    pub rows: Vec<PermissionRow>,
}

pub struct PermissionLabels {
    pub title: String,
    pub description: String,
    pub select_target: String,
    pub permissions: String,
    pub give_access: String,
    pub roles: String,
    pub members: String,
    pub role: String,
    pub member: String,
    pub empty_title: String,
    pub empty_description: String,
}

#[derive(Clone)]
pub enum PermissionAction {
    Select(String),
    Set {
        target: String,
        bit: u64,
        state: PermissionState,
    },
    Remove(String),
    GiveAccess,
}
pub type PermissionHandler<T> = Rc<dyn Fn(PermissionAction, &mut T, &mut Window, &mut Context<T>)>;

pub struct PermissionManager<T: 'static> {
    pub scroll: gpui::ScrollHandle,
    pub panel_id: String,
    /// Natural top, selector height, grid height; captured only during prepaint.
    pub target_layout: Rc<std::cell::Cell<[f32; 3]>>,
    pub labels: PermissionLabels,
    pub targets: Vec<PermissionTarget>,
    pub groups: Vec<PermissionGroup>,
    pub selected: Option<String>,
    pub disabled: bool,
    pub removing: Option<String>,
    pub on_action: PermissionHandler<T>,
}

impl<T: 'static> PermissionManager<T> {
    pub fn render(self, window: &mut Window, cx: &mut Context<T>) -> AnyElement {
        let wide = f32::from(window.viewport_size().width) >= 1280.0;
        let [natural, target_height, editor_height] = self.target_layout.get();
        let estimated_shift = if wide {
            (-f32::from(self.scroll.offset().y) + StickyShift::TOP - natural)
                .clamp(0.0, (editor_height - target_height).max(0.0))
        } else {
            0.0
        };
        let painted_shift = Rc::new(std::cell::Cell::new(0.0));
        let sticky_layout = self.target_layout.clone();
        let (target_layout, grid_layout, scroll_for_sticky) = (
            self.target_layout.clone(),
            self.target_layout.clone(),
            self.scroll.clone(),
        );
        let mut targets = div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(heading(
                "icons/solar-users-group-rounded-bold-duotone.svg",
                &self.labels.select_target,
                tw::blue_400(),
            ))
            .child(self.give_access("permissions-give-access", cx));
        for (index, label) in [
            (0, "@all"),
            (1, self.labels.roles.as_str()),
            (2, self.labels.members.as_str()),
        ] {
            let group: Vec<_> = self
                .targets
                .iter()
                .filter(|t| match index {
                    0 => t.role && t.name == "all",
                    1 => t.role && t.name != "all",
                    _ => !t.role,
                })
                .collect();
            if !group.is_empty() {
                let mut list = div()
                    .w_full()
                    .min_w_0()
                    .mt(px(8.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .mb(px(2.0))
                            .text_size(px(12.0))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(label.to_owned())),
                    );
                for target in group {
                    let slot = crate::scroll_cull::cull::probe_with_shift(
                        window, cx, &self.scroll,
                        SharedString::from(format!("permission-target-slot-{}-{}", self.panel_id, target.id)),
                        estimated_shift, Some(painted_shift.clone()),
                    );
                    let row = slot.visible.then(|| self.target(target, cx));
                    list = list.child(slot.wrap_isolated(row));
                }
                targets = targets.child(list);
            }
        }
        let selected = self.targets.iter().find(|t| Some(&t.id) == self.selected.as_ref());
        let mut editor = div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .when(wide, |d| d.flex_1())
            .when(!wide, |d| d.w_full().flex_none())
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(heading(
                        "icons/solar-shield-bold-duotone.svg",
                        &self.labels.permissions,
                        tw::green_400(),
                    ))
                    .children(selected.map(|t| {
                        div()
                            .min_w_0()
                            .max_w(px(180.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .px(px(10.0))
                            .py(px(4.0))
                            .rounded(px(8.0))
                            .bg(alpha(if t.role { tw::blue_500() } else { tw::purple_500() }, 0.15))
                            .child(target_avatar(t, 14.0))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(12.0))
                                    .text_color(Theme::text_secondary())
                                    .child(SharedString::from(t.name.clone())),
                            )
                    })),
            );
        if let Some(target) = selected {
            for group in &self.groups {
                let mut rows = div().w_full().min_w_0().flex().flex_col();
                for row in &group.rows {
                    let slot = crate::scroll_cull::cull::probe_dense(
                        window, cx, &self.scroll,
                        SharedString::from(format!("permission-detail-slot-{}-{}-{}", self.panel_id, group.id, row.bit)),
                    );
                    let body = slot.visible.then(|| self.permission(target, row, cx));
                    rows = rows.child(slot.wrap_isolated(body));
                }
                editor = editor.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex_none()
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(alpha(Theme::surface_overlay(), 0.4))
                        .overflow_hidden()
                        .child(
                            div()
                                .px(px(16.0))
                                .py(px(12.0))
                                .bg(alpha(Theme::surface_inset(), 0.3))
                                .border_b_1()
                                .border_color(alpha(Theme::border_default(), 0.5))
                                .child(
                                    div()
                                        .text_size(px(16.0))
                                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                        .text_color(Theme::text_primary())
                                        .child(SharedString::from(group.label.clone())),
                                )
                                .child(
                                    div()
                                        .mt(px(2.0))
                                        .text_size(px(12.0))
                                        .text_color(Theme::text_muted())
                                        .child(SharedString::from(group.description.clone())),
                                ),
                        )
                        .child(rows),
                );
            }
        } else {
            editor = editor.child(
                div()
                    .py(px(64.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .size(px(80.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(alpha(Theme::surface_overlay(), 0.3))
                            .child(icon("icons/solar-shield-bold-duotone.svg", 40.0, Theme::text_muted())),
                    )
                    .child(
                        div()
                            .text_size(px(20.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_secondary())
                            .child(SharedString::from(self.labels.empty_title.clone())),
                    )
                    .child(
                        div()
                            .max_w(px(448.0))
                            .text_center()
                            .text_size(px(14.0))
                            .text_color(Theme::text_tertiary())
                            .child(SharedString::from(self.labels.empty_description.clone())),
                    )
                    .child(self.give_access("permissions-empty-give-access", cx)),
            );
        }
        div()
            .w_full()
            .mt(px(24.0))
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(
                div()
                    .child(heading(
                        "icons/solar-shield-bold-duotone.svg",
                        &self.labels.title,
                        Theme::text_tertiary(),
                    ))
                    .child(
                        div()
                            .mt(px(4.0))
                            .text_size(px(14.0))
                            .text_color(Theme::text_tertiary())
                            .child(SharedString::from(self.labels.description.clone())),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .gap(px(16.0))
                    .when(!wide, |d| d.flex_col())
                    .child(
                        StickyShift::new(
                        div()
                            .min_w_0()
                            .when(!wide, |d| d.w_full().flex_none())
                            .when(wide, |d| {
                                let mut d = d.w(gpui::relative(1.0 / 3.0)).flex_none();
                                d.style().align_self = Some(gpui::AlignSelf::FlexStart);
                                d
                            })
                            .relative()
                            .child(targets)
                            .child(
                                gpui::canvas(
                                    move |bounds, window, _| {
                                        let mut next = target_layout.get();
                                        let height = f32::from(bounds.size.height);
                                        if (next[1] - height).abs() > 0.5 {
                                            next[1] = height;
                                            target_layout.set(next);
                                            window.refresh();
                                        }
                                    },
                                    |_, _, _, _| {},
                                )
                                .absolute()
                                .inset_0(),
                            ),
                        scroll_for_sticky,
                        sticky_layout,
                        painted_shift,
                        wide,
                        )
                    )
                    .child(editor)
                    .relative()
                    .child(
                        gpui::canvas(
                            move |bounds, window, _| {
                                let mut next = grid_layout.get();
                                let height = f32::from(bounds.size.height);
                                if (next[2] - height).abs() > 0.5 {
                                    next[2] = height;
                                    grid_layout.set(next);
                                    window.refresh();
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    ),
            )
            .into_any_element()
    }

    fn give_access(&self, id: &'static str, cx: &mut Context<T>) -> AnyElement {
        let action = self.on_action.clone();
        Button::new(id, self.labels.give_access.clone())
            .disabled(self.disabled)
            .on_click(cx.listener(move |this, _, window, cx| action(PermissionAction::GiveAccess, this, window, cx)))
            .into_any_element()
    }

    fn target(&self, target: &PermissionTarget, cx: &mut Context<T>) -> AnyElement {
        let active = self.selected.as_ref() == Some(&target.id);
        let (id, remove_id) = (target.id.clone(), target.id.clone());
        let (select, remove) = (self.on_action.clone(), self.on_action.clone());
        let disabled = self.disabled;
        let removing = self.removing.as_ref() == Some(&target.id);
        div()
            .id(ElementId::Name(format!("permission-target-{id}").into()))
            .w_full()
            .min_w_0()
            .p(px(8.0))
            .rounded(px(8.0))
            .border_1()
            .when(active && Theme::is_dark(), |d| d.border_raised())
            .border_color(if active {
                alpha(Theme::accent_primary(), 0.4)
            } else {
                Theme::border_default()
            })
            .bg(if active {
                Theme::accent_subtle()
            } else {
                alpha(Theme::surface_overlay(), 0.5)
            })
            .when(!disabled, |d| {
                d.cursor_pointer().hover(|s| s.bg(alpha(Theme::surface_inset(), 0.7)))
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                if !disabled {
                    select(PermissionAction::Select(id.clone()), this, window, cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .items_center()
                    .gap(px(6.0))
                    .child(target_avatar(target, 24.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(px(14.0))
                                            .font(crate::theme::inter(FontWeight::MEDIUM))
                                            .text_color(if active {
                                                tw::blue_200()
                                            } else {
                                                Theme::text_secondary()
                                            })
                                            .child(SharedString::from(target.name.clone())),
                                    )
                                    .when(target.primary, |d| {
                                        d.child(icon("icons/solar-star-bold-duotone.svg", 12.0, tw::orange_400()))
                                    })
                                    .when(target.owner, |d| {
                                        d.child(icon("icons/solar-crown-bold-duotone.svg", 12.0, tw::amber_400()))
                                    }),
                            )
                            .children(target.username.as_ref().map(|name| {
                                div()
                                    .text_size(px(12.0))
                                    .text_color(Theme::text_tertiary())
                                    .child(SharedString::from(format!("@{name}")))
                            })),
                    )
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(4.0))
                            .rounded(px(4.0))
                            .text_size(px(12.0))
                            .bg(alpha(if target.role { tw::blue_500() } else { tw::purple_500() }, 0.2))
                            .text_color(if target.role { tw::blue_400() } else { tw::purple_400() })
                            .child(SharedString::from(if target.role {
                                self.labels.role.clone()
                            } else {
                                self.labels.member.clone()
                            })),
                    )
                    .when(target.removable, |d| {
                        d.child(
                            div()
                                .id(ElementId::Name(format!("permission-remove-{remove_id}").into()))
                                .size(px(24.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(4.0))
                                .when(disabled || removing, |d| d.opacity(0.5))
                                .when(!disabled && !removing, |d| {
                                    d.cursor_pointer().hover(|s| s.bg(alpha(tw::red_500(), 0.2)))
                                })
                                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    if !disabled && !removing {
                                        remove(PermissionAction::Remove(remove_id.clone()), this, window, cx);
                                    }
                                }))
                                .child(icon("icons/lucide-x.svg", 16.0, Theme::text_tertiary())),
                        )
                    }),
            )
            .into_any_element()
    }

    fn permission(&self, target: &PermissionTarget, row: &PermissionRow, cx: &mut Context<T>) -> AnyElement {
        let current = PermissionState::from_masks(target.allow, target.deny, row.bit);
        let mut controls = div()
            .absolute()
            .right(px(16.0))
            .top(gpui::relative(0.5))
            .mt(px(-15.0))
            .w(px(86.0))
            .h(px(30.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(Theme::border_default())
            .overflow_hidden()
            .bg(alpha(Theme::surface_overlay(), 0.3));
        for (index, state, path, color) in [
            (0, PermissionState::Deny, "icons/lucide-x.svg", tw::red_500()),
            (
                1,
                PermissionState::Neutral,
                "icons/lucide-minus.svg",
                Theme::surface_inset(),
            ),
            (2, PermissionState::Allow, "icons/lucide-check.svg", tw::green_500()),
        ] {
            let selected = state == current;
            let (id, bit, disabled, action) = (target.id.clone(), row.bit, self.disabled, self.on_action.clone());
            controls = controls.child(
                div()
                    .id(ElementId::Name(
                        format!("permission-{}-{}-{index}", target.id, bit).into(),
                    ))
                    .absolute()
                    .left(px(index as f32 * 28.0))
                    .top_0()
                    .size(px(28.0))
                    .when(index < 2, |d| d.border_r_1().border_color(Theme::border_default()))
                    .when(index == 0, |d| d.rounded_l(px(7.0)))
                    .when(index == 2, |d| d.rounded_r(px(7.0)))
                    .when(selected, |d| d.bg(color))
                    .when(!disabled, |d| {
                        d.cursor_pointer()
                            .when(!selected, |d| d.hover(|s| s.bg(alpha(color, 0.2))))
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if !disabled {
                            action(
                                PermissionAction::Set {
                                    target: id.clone(),
                                    bit,
                                    state,
                                },
                                this,
                                window,
                                cx,
                            );
                        }
                    }))
                    .child(icon(
                        path,
                        16.0,
                        if selected {
                            if state == PermissionState::Neutral {
                                Theme::text_primary()
                            } else {
                                tw::white()
                            }
                        } else {
                            Theme::text_tertiary()
                        },
                    ).absolute().left(px(6.0)).top(px(6.0))),
            );
        }
        div()
            .relative()
            .min_h(px(51.0))
            .px(px(16.0))
            .pr(px(114.0))
            .py(px(10.0))
            .border_b_1()
            .border_color(alpha(Theme::border_default(), 0.5))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(17.5))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .child(SharedString::from(row.label.clone())),
                    )
                    .child(
                        div()
                            .mt(px(2.0))
                            .text_size(px(12.0))
                            .line_height(px(16.5))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(row.description.clone())),
                    ),
            )
            .child(controls)
            .into_any_element()
    }
}

fn heading(path: &'static str, label: &str, color: Rgba) -> AnyElement {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(icon(path, 18.0, color))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .whitespace_normal()
                .text_size(px(16.0))
                .line_height(px(22.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_secondary())
                .child(SharedString::from(label.to_owned())),
        )
        .into_any_element()
}

fn target_avatar(target: &PermissionTarget, size: f32) -> AnyElement {
    let avatar = div()
        .size(px(size))
        .flex_none()
        .rounded_full()
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center();
    if target.role {
        avatar
            .bg(target.color)
            .border_1()
            .border_color(Theme::border_default())
            .into_any_element()
    } else if let Some(image) = &target.avatar {
        avatar
            .child(
                gpui::img(image.clone())
                    .size_full()
                    .rounded_full()
                    .object_fit(gpui::ObjectFit::Cover),
            )
            .into_any_element()
    } else {
        avatar
            .bg(Theme::surface_inset())
            .text_size(px(size * 0.5))
            .text_color(Theme::text_secondary())
            .child(SharedString::from(
                target
                    .name
                    .chars()
                    .next()
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_default(),
            ))
            .into_any_element()
    }
}

/// The left column of the permission editor: it stays `top` below the top of the scroll area while the page scrolls, until
/// it would leave the editor beside it. The shift is worked out while the frame is prepainted, from the scroll offset
/// of that very frame: the wheel easing moves the offset during the scroll area's own prepaint, so a shift computed
/// when the page was built trailed it by a step and the column wobbled (moved up, then snapped back).
struct StickyShift {
    child: AnyElement,
    scroll: gpui::ScrollHandle,
    /// Natural top, own height, height of the whole editor row (see `target_layout`).
    layout: Rc<std::cell::Cell<[f32; 3]>>,
    painted_shift: Rc<std::cell::Cell<f32>>,
    enabled: bool,
}

impl StickyShift {
    const TOP: f32 = 24.0;

    fn new(
        child: impl IntoElement,
        scroll: gpui::ScrollHandle,
        layout: Rc<std::cell::Cell<[f32; 3]>>,
        painted_shift: Rc<std::cell::Cell<f32>>,
        enabled: bool,
    ) -> Self {
        Self { child: child.into_any_element(), scroll, layout, painted_shift, enabled }
    }
}

impl IntoElement for StickyShift {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl gpui::Element for StickyShift {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> (gpui::LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector: Option<&gpui::InspectorElementId>,
        bounds: gpui::Bounds<gpui::Pixels>,
        _state: &mut (),
        window: &mut Window,
        cx: &mut gpui::App,
    ) {
        let [_, own, row] = self.layout.get();
        let natural = f32::from(bounds.origin.y - self.scroll.bounds().origin.y - self.scroll.offset().y);
        self.layout.set([natural, own, row]);
        let shift = if self.enabled {
            // `bounds` is where the column sits on screen without a shift, scrolled by the live offset
            let wanted = f32::from(self.scroll.bounds().origin.y) + Self::TOP - f32::from(bounds.origin.y);
            wanted.clamp(0.0, (row - own).max(0.0))
        } else {
            0.0
        };
        self.painted_shift.set(shift);
        window.with_element_offset(gpui::point(px(0.0), px(shift)), |window| {
            self.child.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector: Option<&gpui::InspectorElementId>,
        _bounds: gpui::Bounds<gpui::Pixels>,
        _state: &mut (),
        _prepaint: &mut (),
        window: &mut Window,
        cx: &mut gpui::App,
    ) {
        self.child.paint(window, cx);
    }
}
