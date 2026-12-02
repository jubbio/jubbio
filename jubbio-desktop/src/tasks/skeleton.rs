//! Loading placeholders use the page's tab order, breakpoints, ticket shape and card dimensions.
//! Static placeholders avoid keeping an animation loop alive while a request is pending.
use super::*;

pub(super) fn bar(width: f32, height: f32) -> gpui::Div {
    div()
        .w(gpui::relative(width))
        .h(px(height))
        .flex_none()
        .rounded(px(4.0))
        .bg(alpha(Theme::surface_overlay(), 0.75))
}

fn panel() -> gpui::Div {
    div()
        .w_full()
        .min_w_0()
        .rounded(px(14.0))
        .border_1()
        .border_color(Theme::border_default())
        .bg(Theme::surface_raised())
        .overflow_hidden()
        .flex()
        .flex_col()
}

impl HomeView {
    pub(super) fn tasks_skeleton(&self, tab: Tab, cx: &mut Context<Self>) -> AnyElement {
        let mut content = div()
            .w_full()
            .flex_none()
            .flex()
            .flex_col()
            .px(px(self.tasks_padding()))
            .pt(px(26.0))
            .gap(px(28.0));
        if tab != Tab::Rewards {
            content = content.child(self.tasks_daily_skeleton());
            content = content
                .child(self.tasks_section_heading(
                    crate::i18n::tr(if tab == Tab::Discover {
                        "tasks.forYou"
                    } else {
                        "tasks.earnPoints"
                    }),
                    if tab == Tab::Tasks {
                        crate::i18n::tr("tasks.tasksDescription")
                    } else {
                        ""
                    },
                    if tab == Tab::Discover {
                        Some(crate::i18n::tr("tasks.allTasks"))
                    } else {
                        None
                    },
                    cx,
                ))
                .child(self.tasks_mission_skeleton());
        }
        if tab != Tab::Tasks {
            content = content
                .child(self.tasks_rewards_skeleton(cx))
                // These texts and pictures are already known; the independently loaded catalog
                // price uses its own placeholder in the real component.
                .child(self.tasks_character_rewards(cx))
                .child(
                    div()
                        .w_full()
                        .pt(px(23.0))
                        .border_t_1()
                        .border_color(Theme::border_subtle())
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(self.tasks_section_heading(crate::i18n::tr("referrals.history"), "", None, cx))
                        .child(panel().rounded(px(12.0)).children((0..3).map(|index| {
                            div()
                                .w_full()
                                .h(px(55.0))
                                .px(px(15.0))
                                .flex()
                                .items_center()
                                .gap(px(11.0))
                                .when(index > 0, |d| d.border_t_1().border_color(Theme::border_subtle()))
                                .child(bar(1.0, 30.0).w(px(30.0)).rounded(px(9.0)))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap(px(5.0))
                                        .child(bar(0.35, 12.0))
                                        .child(bar(0.2, 10.0)),
                                )
                                .child(bar(1.0, 12.0).w(px(55.0)))
                        }))),
                );
        }
        content.into_any_element()
    }

    fn tasks_daily_skeleton(&self) -> AnyElement {
        let stub = if self.tasks_width() <= 520.0 { 48.0 } else { 56.0 };
        let overflow =
            3.0 * (self.tasks_daily_width() + 12.0) - 12.0 > self.tasks_width() - self.tasks_padding() * 2.0 + 2.0;
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(s(crate::i18n::tr("tasks.dailyTitle"))),
                    )
                    .child(bar(1.0, 12.0).w(px(200.0)).my(px(3.0)))
                    .when(overflow, |d| {
                        d.child(
                            div()
                                .absolute()
                                .right_0()
                                .bottom_0()
                                .flex()
                                .gap(px(4.0))
                                .children((0..2).map(|_| bar(1.0, 30.0).w(px(30.0)).rounded_full())),
                        )
                    }),
            )
            .child(div().w_full().overflow_hidden().pt(px(20.0)).pb(px(14.0)).child(
                div().flex().items_start().gap(px(12.0)).children((0..3).map(|index| {
                    div()
                        .w(px(self.tasks_daily_width()))
                        .flex_none()
                        .min_h(px(194.0))
                        .relative()
                        .border_1()
                        .border_color(alpha(Theme::border_default(), 0.0))
                        .child(ticket::background(
                            stub + 0.5,
                            Theme::surface_raised(),
                            Theme::border_default(),
                        ))
                        .when(index < 2, |d| d.child(ticket::connector()))
                        .child(
                            div()
                                .absolute()
                                .top(px(-12.0))
                                .right(px(18.0))
                                .w(px(85.0))
                                .h(px(28.0))
                                .rounded(px(5.0))
                                .bg(Theme::surface_overlay()),
                        )
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .child(
                                    div()
                                        .w(px(stub))
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(bar(1.0, 28.0).w(px(28.0)).rounded(px(6.0))),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .px(px(20.0))
                                        .pt(px(20.0))
                                        .pb(px(16.0))
                                        .flex()
                                        .flex_col()
                                        .child(div().h(px(22.95)).child(bar(0.75, 17.0)))
                                        .child(
                                            div()
                                                .mt(px(8.0))
                                                .mb(px(14.0))
                                                .h(px(59.4))
                                                .flex()
                                                .flex_col()
                                                .gap(px(8.0))
                                                .child(bar(0.98, 12.0))
                                                .child(bar(0.9, 12.0))
                                                .child(bar(0.65, 12.0)),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap(px(4.0))
                                                .child(
                                                    div()
                                                        .h(px(16.0))
                                                        .flex()
                                                        .justify_between()
                                                        .child(bar(0.4, 10.0))
                                                        .child(bar(0.12, 10.0)),
                                                )
                                                .child(bar(1.0, 4.0)),
                                        )
                                        .child(bar(1.0, 36.0).mt(px(10.0)).rounded(px(8.0))),
                                ),
                        )
                })),
            ))
            .into_any_element()
    }

    fn tasks_mission_skeleton(&self) -> AnyElement {
        let narrow = self.tasks_width() <= 760.0;
        let mission = panel().child(bar(1.0, 137.0).rounded(px(0.0))).child(
            div()
                .p(px(18.0))
                .flex()
                .flex_col()
                .gap(px(7.0))
                .child(bar(0.6, 23.0))
                .child(
                    div()
                        .h(px(40.0))
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(bar(1.0, 12.0))
                        .child(bar(0.85, 12.0)),
                )
                .child(
                    div()
                        .mt(px(8.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(bar(0.38, 20.0))
                        .child(bar(0.25, 32.0)),
                )
                .child(bar(0.5, 14.0))
                .child(
                    div()
                        .mt(px(13.0))
                        .pt(px(12.0))
                        .border_t_1()
                        .border_color(Theme::border_subtle())
                        .child(bar(0.3, 14.0)),
                ),
        );
        let featured = panel()
            .h_full()
            .p(px(19.0))
            .gap(px(9.0))
            .child(bar(0.5, 14.0))
            .child(bar(0.65, 27.0))
            .child(bar(0.95, 20.0))
            .child(
                div()
                    .h(px(116.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(bar(1.0, 74.0).w(px(131.0)).rounded(px(12.0))),
            )
            .child(div().flex_1())
            .child(bar(1.0, 4.0))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(bar(0.2, 10.0))
                    .child(bar(0.25, 10.0)),
            )
            .child(bar(1.0, 36.0).mt(px(2.0)).rounded(px(8.0)));
        div()
            .w_full()
            .flex()
            .when(narrow, |d| d.flex_col())
            .gap(px(18.0))
            .child(div().flex_1().min_w_0().child(mission))
            .child(
                div()
                    .w(gpui::relative(if narrow { 1.0 } else { 1.0 / 2.45 }))
                    .min_w_0()
                    .flex_none()
                    .child(featured),
            )
            .into_any_element()
    }

    fn tasks_rewards_skeleton(&self, cx: &mut Context<Self>) -> AnyElement {
        let narrow = self.tasks_width() <= 520.0;
        let art_height = if narrow {
            162.0
        } else if self.tasks_width() <= 760.0 {
            115.0
        } else {
            148.0
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(self.tasks_section_heading(
                crate::i18n::tr("tasks.rewards"),
                crate::i18n::tr("tasks.rewardsDescription"),
                None,
                cx,
            ))
            .child(
                div()
                    .w_full()
                    .grid()
                    .grid_cols(if narrow { 1 } else { 3 })
                    .gap(px(15.0))
                    .children((0..3).map(|_| {
                        panel()
                            .min_h(px(if narrow { 162.0 } else { 290.0 }))
                            .when(narrow, |d| d.flex_row())
                            .child(
                                div()
                                    .when(narrow, |d| d.w(px(118.0)).flex_none())
                                    .when(!narrow, |d| d.w_full())
                                    .h(px(art_height))
                                    .bg(alpha(Theme::surface_overlay(), 0.35))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(bar(0.6, 65.0).max_w(px(145.0)).rounded(px(12.0))),
                            )
                            .child(
                                div()
                                    .p(px(if narrow { 15.0 } else { 16.0 }))
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(bar(0.5, 16.0))
                                    .child(bar(0.7, 22.0).mt(px(4.0)))
                                    .child(
                                        div()
                                            .mt(px(12.0))
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(8.0))
                                            .child(bar(0.4, 18.0))
                                            .child(bar(1.0, 31.0).w(px(90.0)).rounded(px(8.0))),
                                    ),
                            )
                    })),
            )
            .child(div().mt(px(3.0)).child(bar(0.7, 18.0)))
            .into_any_element()
    }
}
