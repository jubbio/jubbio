use super::*;

impl<T: 'static> SettingPanelLayout<T> {
    pub(super) fn unsaved_bar(&mut self, cx: &mut Context<T>) -> AnyElement {
        let (saving, invalid, hide_save, flash, enter) = (
            self.saving,
            self.invalid,
            self.hide_save,
            self.bar_flash,
            self.bar_enter,
        );
        let (on_revert, on_save) = (self.on_revert.clone(), self.on_save.clone());
        let base_bg = if crate::theme::Theme::kind() == crate::theme::ThemeKind::Light {
            alpha(Theme::surface_raised(), 0.95)
        } else {
            Theme::surface_scrim()
        };
        let red = tw::red_500();
        let mix = |from: Rgba, to: Rgba| crate::theme::mix(from, to, flash);
        let bg = mix(base_bg, alpha(red, 0.15));
        let border = mix(Theme::border_default(), alpha(red, 0.6));
        let disabled = saving || invalid;
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(-8.0 * (1.0 - enter)))
            .pb(px(16.0))
            .pt(px(8.0))
            .flex()
            .justify_center()
            .opacity(enter)
            .child(
                div()
                    .debug_selector(|| "setting-panel-save-bar".into())
                    .block_mouse_except_scroll()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .p(px(10.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(border)
                    .bg(bg)
                    .shadow_lg()
                    .child(
                        crate::Button::new("setting-panel-revert", self.labels.revert.clone())
                            .variant(crate::ButtonVariant::Ghost)
                            .disabled(saving)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(revert) = &on_revert {
                                    revert(this, window, cx);
                                }
                            })),
                    )
                    .when(!hide_save, |bar| {
                        bar.child(
                            crate::Button::new(
                                "setting-panel-save",
                                if saving {
                                    self.labels.saving.clone()
                                } else {
                                    self.labels.save_changes.clone()
                                },
                            )
                            .disabled(disabled)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(save) = &on_save {
                                    save(this, window, cx);
                                }
                            })),
                        )
                    }),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, Render, TestAppContext};

    #[derive(Default)]
    struct Fixture {
        saves: usize,
        reverts: usize,
        background_clicks: usize,
    }

    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let mut panel = SettingPanelLayout::new(PanelLabels {
                revert: "Undo".into(),
                saving: "Saving".into(),
                save_changes: "Save".into(),
            })
            .on_save(Rc::new(|this: &mut Self, _, _| this.saves += 1))
            .on_revert(Rc::new(|this, _, _| this.reverts += 1));
            div()
                .relative()
                .size_full()
                .child(
                    div()
                        .id("underlying-setting")
                        .size_full()
                        .on_click(cx.listener(|this, _, _, _| this.background_clicks += 1)),
                )
                .child(panel.unsaved_bar(cx))
        }
    }

    #[gpui::test]
    fn save_bar_blocks_clicks_only_inside_its_bounds(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, _| Fixture::default());
        cx.update(|window, app| window.draw(app).clear());
        let bar = cx.debug_bounds("setting-panel-save-bar").unwrap();
        let save = point(bar.center().x + bar.size.width * 0.25, bar.center().y);
        let revert = point(bar.center().x - bar.size.width * 0.25, bar.center().y);
        cx.simulate_click(save, Modifiers::none());
        cx.simulate_click(revert, Modifiers::none());
        cx.simulate_click(point(bar.center().x, bar.top() + px(5.0)), Modifiers::none());
        cx.update(|_, app| {
            assert_eq!(view.read(app).saves, 1);
            assert_eq!(view.read(app).reverts, 1);
            assert_eq!(view.read(app).background_clicks, 0);
        });
        cx.simulate_click(point(bar.left() - px(8.0), save.y), Modifiers::none());
        cx.update(|_, app| assert_eq!(view.read(app).background_clicks, 1));
    }
}
