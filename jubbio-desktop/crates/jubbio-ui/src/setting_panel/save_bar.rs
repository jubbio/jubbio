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
