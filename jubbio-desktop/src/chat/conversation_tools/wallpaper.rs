//! Keep the same landscape and focal point in the picker and in the fixed chat viewport.
use super::*;
use crate::{
    theme::{alpha, mix},
    ui::{action_icons, icon, Switch, SwitchSize},
};
use gpui::{canvas, point, size, Bounds, Corners, Pixels, ImgResourceLoader, Resource};

/// Draws the small copy until the full landscape is ready, so the chat never waits on a bare background.
fn landscape(path: &'static str, small: Option<&'static str>, corners: Corners<Pixels>) -> impl IntoElement {
    canvas(
        move |_, window, cx| {
            let mut load = |path: &'static str| {
                window.use_asset::<ImgResourceLoader>(&Resource::Embedded(path.into()), cx).and_then(|image| image.ok())
            };
            load(path).or_else(|| small.and_then(load))
        },
        move |bounds, loaded, window, _| {
            let Some(image) = loaded else { return };
            let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let (x, y, w, h) = model::cover_scene(width, height);
            if w > 0. && h > 0. {
                let area = Bounds::new(bounds.origin + point(px(x), px(y)), size(px(w), px(h)));
                let _ = window.paint_image_cropped(area, bounds, corners, image);
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}

impl HomeView {
    /// Corners of the card the chat sits in. Its `overflow_hidden` clips to a rectangle, so the wallpaper rounds itself.
    pub(crate) fn shape_conversation_card(&mut self, fullscreen_call: bool, below_call: bool) {
        let corners = &mut self.message_ui.conversation.card_corners;
        *corners = Corners::all(px(if fullscreen_call { 12. } else { 8. }));
        if below_call && !fullscreen_call {
            corners.top_left = px(0.);
            corners.top_right = px(0.);
        }
    }

    pub(crate) fn wallpaper_scene(&self) -> Option<(&'static str, u32, &'static str)> {
        let scope = self.current_pair().filter(|s| self.shows_current(s))?;
        let state = &self.message_ui.conversation;
        let theme = state.settings.as_ref()?.theme;
        let (path, night) = theme.scene(state.standard.contains(&scope.channel))?;
        Some((path, night, theme.name()))
    }

    pub(crate) fn conversation_wallpaper(&self) -> Option<AnyElement> {
        let (path, night, name) = self.wallpaper_scene()?;
        let small = self.message_ui.conversation.settings.as_ref().and_then(|settings| settings.theme.small());
        let corners = self.message_ui.conversation.card_corners;
        let wash = if Theme::is_dark() {
            mix(gpui::rgb(night), Theme::surface_raised(), 0.38)
        } else {
            Theme::surface_raised()
        };
        Some(
            div()
                .debug_selector(move || format!("dm-wallpaper-{name}"))
                .absolute()
                .inset_0()
                .size_full()
                .overflow_hidden()
                .child(landscape(path, small, corners))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded_tl(corners.top_left)
                        .rounded_tr(corners.top_right)
                        .rounded_bl(corners.bottom_left)
                        .rounded_br(corners.bottom_right)
                        .bg(gpui::linear_gradient(
                            if crate::i18n::rtl() { 270. } else { 90. },
                            gpui::linear_color_stop(alpha(wash, 0.83), 0.),
                            gpui::linear_color_stop(alpha(wash, 0.72), 0.76),
                        )),
                )
                .into_any_element(),
        )
    }

    pub(crate) fn conversation_settings_trigger(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let scope = self.current_pair()?.clone();
        Some(
            div()
                .id("conversation-settings")
                .debug_selector(|| "conversation-settings".into())
                .group("conversation-preferences")
                .size(px(32.))
                .rounded(px(6.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.5)))
                .child(
                    icon("icons/solar-settings-bold.svg", 20., Theme::text_tertiary())
                        .group_hover("conversation-preferences", |s| s.text_color(Theme::text_primary())),
                )
                .simple_tooltip_at(
                    "conversation-settings-tip",
                    [SharedString::from(tr("conversation.preferences"))],
                    crate::ui::tooltip::Side::Bottom,
                )
                .on_click(cx.listener(move |view, _, _, cx| {
                    if !view.shows_current(&scope) {
                        return;
                    }
                    view.message_ui.conversation.panel = Some(Panel::Preferences);
                    view.refresh_pair(None, cx);
                    cx.notify();
                }))
                .into_any_element(),
        )
    }

    fn theme_sample(
        &self,
        theme: ThemeId,
        active: bool,
        enabled: bool,
        height: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = theme.name();
        let text = tr(match theme {
            ThemeId::Default => "conversation.default",
            ThemeId::Ocean => "conversation.ocean",
            ThemeId::Forest => "conversation.forest",
            ThemeId::Sunset => "conversation.sunset",
        });
        let mut art = div()
            .relative()
            .w_full()
            .h(px(height))
            .rounded(px(12.))
            .bg(Theme::surface_inset())
            .flex()
            .items_center()
            .justify_center();
        art = if let Some(path) = theme.small() {
            // A wide sample has no horizontal slack, so centred cover keeps the CSS focal point.
            // Unlike a clipped canvas, the image element also rounds the visible corners.
            art.child(
                gpui::img(path)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(12.))
                    .object_fit(gpui::ObjectFit::Cover),
            )
        } else {
            art.child(icon(
                "icons/solar-gallery-off-bold-duotone.svg",
                24.,
                Theme::text_tertiary(),
            ))
        };
        let art = art
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(alpha(Theme::border_strong(), 0.5)),
            )
            // CSS ring-2 with ring-offset-2 sits outside the sample.
            .child(
                div()
                    .absolute()
                    .top(px(-4.))
                    .right(px(-4.))
                    .bottom(px(-4.))
                    .left(px(-4.))
                    .rounded(px(16.))
                    .border_2()
                    .border_color(alpha(Theme::border_strong(), 0.))
                    .when(active, |el| el.border_color(Theme::accent_primary_text()))
                    .when(!active && enabled, |el| {
                        el.group_hover("theme-sample", |s| s.border_color(Theme::border_strong()))
                    }),
            )
            .when(active, |el| {
                el.child(
                    div()
                        .absolute()
                        .top(px(8.))
                        .when(crate::i18n::rtl(), |d| d.right(px(8.)))
                        .when(!crate::i18n::rtl(), |d| d.left(px(8.)))
                        .size(px(20.))
                        .rounded_full()
                        .bg(Theme::accent_primary())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(action_icons::CHECK, 14., Theme::on_accent_button())),
                )
            });
        div()
            .id(SharedString::from(format!("theme-{name}")))
            .debug_selector(move || format!("theme-{name}"))
            .group("theme-sample")
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.))
            .child(art)
            .child(
                div()
                    .min_w_0()
                    .w_full()
                    .text_center()
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .font(inter(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    }))
                    .text_color(if active {
                        Theme::text_primary()
                    } else {
                        Theme::text_secondary()
                    })
                    .child(text),
            )
            .when(enabled && !active, |el| {
                el.cursor_pointer().on_click(
                    cx.listener(move |view, _, _, cx| view.refresh_pair(Some(serde_json::json!({"theme":name})), cx)),
                )
            })
            .into_any_element()
    }

    pub(super) fn preferences_panel(&self, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        let state = &self.message_ui.conversation;
        let enabled = state.request.is_none();
        let short = f32::from(window.viewport_size().height) <= 600.;
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(if short { 16. } else { 20. }))
            .child(title(tr("conversation.preferences")).text_size(px(18.)).pr(px(40.)).line_height(px(24.)));
        let Some(prefs) = &state.settings else {
            return body.child(
                control(
                    "pair-retry",
                    tr(if enabled {
                        "conversation.retry"
                    } else {
                        "auth.pleaseWait"
                    }),
                    false,
                    enabled,
                )
                .when(enabled, |b| {
                    b.on_click(cx.listener(|view, _, _, cx| view.refresh_pair(None, cx)))
                }),
            );
        };
        let mut grid = div().flex().flex_col().gap(px(14.)).child(
            label(tr("conversation.theme"))
                .mb(px(-2.))
                .text_size(px(14.))
                .line_height(px(20.))
                .font(inter(FontWeight::MEDIUM))
                .text_color(Theme::text_secondary()),
        );
        for pair in [[ThemeId::Default, ThemeId::Ocean], [ThemeId::Forest, ThemeId::Sunset]] {
            let mut row = div().flex().gap(px(14.)).w_full();
            for theme in pair {
                row = row.child(self.theme_sample(
                    theme,
                    prefs.theme == theme,
                    enabled,
                    if short { 64. } else { 80. },
                    cx,
                ));
            }
            grid = grid.child(row);
        }
        let local = self.current_pair().is_some_and(|s| state.standard.contains(&s.channel));
        let next = !prefs.enabled;
        let toggle = |id: &'static str, checked: bool, unavailable: bool| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .flex()
                .items_start()
                .gap(px(12.))
                .w_full()
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(Theme::text_primary())
                .when(!unavailable, |row| row.cursor_pointer())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .when(id == "receipt-switch", |d| d.font(inter(FontWeight::MEDIUM)))
                        .child(tr(if id == "receipt-switch" {
                            "conversation.receipts"
                        } else {
                            "conversation.standard"
                        }))
                        .when(id == "receipt-switch", |d| {
                            d.child(label(tr("conversation.mutual"))
                                .font(inter(FontWeight::NORMAL))
                                .text_color(Theme::text_tertiary())
                                .text_size(px(12.))
                                .line_height(px(20.)))
                        }),
                )
                .child(
                    Switch::new((gpui::ElementId::from(id), "toggle"), checked)
                        .size(SwitchSize::Sm)
                        .pressed(false)
                        .disabled(unavailable),
                )
        };
        body = body
            .child(grid)
            .child(
                toggle("conversation-local", local, false)
                    .on_click(cx.listener(|view, _, _, cx| view.toggle_standard(cx))),
            )
            .child(
                toggle("receipt-switch", prefs.enabled, !enabled)
                    .pt(px(16.))
                    .border_t_1()
                    .border_color(Theme::border_default())
                    .when(enabled, |row| {
                        row.on_click(cx.listener(move |view, _, _, cx| {
                            view.refresh_pair(Some(serde_json::json!({"enabled":next})), cx)
                        }))
                    }),
            );
        body
    }
}
