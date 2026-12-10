//! The Appearance page as the web draws it (`AppearanceSettings.tsx`): every pick-one group is a rounded list of
//! radio rows (`divide-y`, the picked row tinted with `accent-subtle`), the layout and density groups have their
//! picture on the right (30 %), and the custom colour (Nexus) is a framed card with the mode / intensity swatches and
//! a live preview.
use super::*;

/// One row of a radio list.
fn radio_dot(selected: bool) -> gpui::Div {
    div()
        .size(px(16.0))
        .flex_none()
        .rounded_full()
        .border_2()
        .border_color(if selected { Theme::accent_primary() } else { Theme::border_strong() })
        .when(selected, |dot| dot.bg(Theme::accent_primary()))
        .flex()
        .items_center()
        .justify_center()
        .when(selected, |dot| dot.child(div().size(px(6.0)).rounded_full().bg(Theme::surface_raised())))
}

fn small_button(id: &'static str, icon_path: &'static str, label: SharedString, muted: bool) -> gpui::Stateful<gpui::Div> {
    let ink = if muted { Theme::text_muted() } else { Theme::text_secondary() };
    div().id(id).flex().items_center().gap(px(6.0)).px(px(10.0)).py(px(6.0)).rounded(px(8.0)).cursor_pointer()
        .bg(Theme::surface_overlay()).hover(|style| style.bg(Theme::interactive_active()))
        .text_size(px(12.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(ink)
        .child(icon(icon_path, 12.0, ink))
        .child(label)
}

/// The rounded frame of a radio list / the custom colour box: `rounded-xl border bg-surface-raised/50 divide-y`.
fn list_frame(children: Vec<AnyElement>) -> gpui::Div {
    let mut frame = div().w_full().flex().flex_col().rounded(px(12.0)).border_1().border_color(Theme::border_default())
        .bg(alpha(Theme::surface_raised(), 0.5)).overflow_hidden();
    for (index, child) in children.into_iter().enumerate() {
        if index > 0 {
            frame = frame.child(div().w_full().h(px(1.0)).bg(Theme::border_default()));
        }
        frame = frame.child(child);
    }
    frame
}

impl HomeView {
    /// The Nexus card: custom accent colour with the mode / intensity swatches and a live preview.
    pub(super) fn custom_color_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let d = self.settings.as_ref().unwrap().appearance.clone();
        let has_nexus = self.has_nexus();
        let custom = d.theme == "custom";
        let neutral = d.accent_color.as_deref() == Some("-1");
        let hue = d.accent_color.as_deref().and_then(|hue| hue.parse::<f32>().ok()).filter(|hue| *hue >= 0.0).unwrap_or(264.0).clamp(0.0, 360.0);
        let dark = d.color_mode != "light";
        let pastel = d.color_intensity == "pastel";

        let header = div().w_full().flex().items_center().justify_between().px(px(16.0)).pt(px(12.0)).pb(px(4.0))
            .child(div().flex().items_center().gap(px(8.0))
                .child(icon("icons/lucide-palette.svg", 16.0, Theme::accent_primary_text()))
                .child(div().text_size(px(14.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_secondary()).child(tr("appearance.customColor")))
                .child(div().flex().items_center().gap(px(4.0)).px(px(8.0)).py(px(2.0)).rounded_full()
                    .bg(alpha(Theme::accent_primary(), 0.2)).border_1().border_color(Theme::accent_border())
                    .text_size(px(10.0)).font(crate::theme::inter(FontWeight::BOLD)).text_color(Theme::accent_primary_text())
                    .child(icon("icons/lucide-crown.svg", 12.0, Theme::accent_primary_text()))
                    .child("NEXUS")))
            .when(!has_nexus, |header| header.child(
                div().id("appearance-unlock").flex().items_center().gap(px(6.0)).px(px(12.0)).py(px(6.0)).rounded_full().cursor_pointer()
                    .bg(Theme::accent_primary()).hover(|style| style.bg(Theme::accent_primary_hover()))
                    .text_size(px(11.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_on_accent())
                    .child(icon("icons/lucide-crown.svg", 12.0, Theme::text_on_accent()))
                    .child(tr("appearance.unlockWithNexus"))
                    .on_click(cx.listener(|this, _, _, cx| this.settings_select_tab(Tab::Subscription, cx))),
            ));
        let desc = div().px(px(16.0)).pb(px(12.0)).text_size(px(11.0)).text_color(Theme::text_muted()).child(tr("appearance.customColorDesc"));

        // the radio row of the custom colour, with the buttons while it is the picked theme
        let (accent_now, _) = (Theme::accent_swatch(hue, neutral, true, pastel).1, ());
        let hex = format!("#{:02x}{:02x}{:02x}", (accent_now.r * 255.0).round() as u8, (accent_now.g * 255.0).round() as u8, (accent_now.b * 255.0).round() as u8);
        let buttons = custom.then(|| {
            div().flex_none().flex().items_center().gap(px(8.0))
                .child(small_button("appearance-random", "icons/lucide-shuffle.svg", tr("appearance.randomize").into(), false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings_set_appearance(cx, |d| { d.theme = "custom".to_owned(); d.accent_color = Some(format!("{:.0}", crate::theme::random_hue())); });
                    })))
                .child(small_button("appearance-neutral", "icons/lucide-palette.svg", tr("appearance.neutral").into(), false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings_set_appearance(cx, |d| { d.theme = "custom".to_owned(); d.accent_color = Some("-1".to_owned()); });
                    })))
                .child(small_button("appearance-reset", "icons/lucide-rotate-ccw.svg", tr("appearance.resetColor").into(), true)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings_set_appearance(cx, |d| {
                            d.theme = "dark".to_owned(); d.accent_color = None; d.color_mode = "dark".to_owned(); d.color_intensity = "vivid".to_owned();
                        });
                    })))
                .into_any_element()
        });
        let label = div().flex().items_center().gap(px(8.0))
            .child(div().text_size(px(14.0)).line_height(px(16.0)).font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(if custom { Theme::accent_primary_text() } else { Theme::text_secondary() }).child(tr("appearance.customColor")))
            .when(custom && d.accent_color.is_some(), |row| row.child(
                div().px(px(6.0)).py(px(2.0)).rounded(px(4.0)).bg(alpha(Theme::surface_overlay(), 0.8))
                    .text_size(px(11.0)).font_family("Consolas").text_color(Theme::text_muted())
                    .child(if neutral { SharedString::from(tr("appearance.neutral")) } else { SharedString::from(hex) })));
        let radio = div().id("appearance-custom").w_full().flex().items_center().gap(px(12.0)).px(px(16.0)).py(px(12.0))
            .when(has_nexus, |d| d.cursor_pointer())
            .when(!has_nexus, |d| d.opacity(0.6))
            .when(custom, |d| d.bg(Theme::accent_subtle()))
            .active(|style| style.bg(Theme::interactive_hover()))
            .child(radio_dot(custom))
            .child(icon("icons/lucide-palette.svg", 16.0, if custom { Theme::accent_primary_text() } else { Theme::text_tertiary() }))
            .child(div().flex_1().min_w_0().flex().flex_col().gap(px(4.0)).child(label)
                .child(div().text_size(px(11.0)).text_color(Theme::text_muted()).child(tr("appearance.customColorDesc"))))
            .children(buttons)
            .on_click(cx.listener(move |this, _, _, cx| {
                if !has_nexus { return; }
                this.settings_set_appearance(cx, |d| {
                    if d.theme != "custom" {
                        d.theme = "custom".to_owned();
                        d.accent_color = Some(format!("{:.0}", crate::theme::random_hue()));
                    }
                });
            }))
            .into_any_element();

        let mut rows = vec![radio];
        if custom {
            rows.push(div().w_full().flex().gap(px(10.0)).px(px(16.0)).py(px(12.0)).bg(alpha(Theme::surface_overlay(), 0.3))
                .child(div().mt(px(2.0)).size(px(16.0)).flex_none().rounded_full().bg(Theme::accent_subtle()).flex().items_center().justify_center()
                    .text_size(px(10.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::accent_primary_text()).child("i"))
                .child(div().flex_1().min_w_0().text_size(px(11.0)).line_height(px(18.0)).text_color(Theme::text_secondary()).child(tr("appearance.colorAdjustmentInfo")))
                .into_any_element());
            // hue slider + the four mode / intensity swatches
            let mut swatches = div().w_full().flex().gap(px(6.0));
            for (index, (mode_dark, pastel_swatch, mode_key, intensity_key)) in [
                (true, false, "appearance.modeDark", "appearance.intensityVivid"),
                (true, true, "appearance.modeDark", "appearance.intensityPastel"),
                (false, false, "appearance.modeLight", "appearance.intensityVivid"),
                (false, true, "appearance.modeLight", "appearance.intensityPastel"),
            ].into_iter().enumerate() {
                let selected = dark == mode_dark && pastel == pastel_swatch;
                let (surface, accent) = Theme::accent_swatch(hue, neutral, mode_dark, pastel_swatch);
                let (mode, intensity) = (if mode_dark { "dark" } else { "light" }, if pastel_swatch { "pastel" } else { "vivid" });
                swatches = swatches.child(
                    div().id(("appearance-swatch", index)).flex_1().flex().flex_col().items_center().gap(px(6.0)).py(px(8.0)).rounded(px(8.0)).cursor_pointer()
                        .when(selected, |d| d.bg(alpha(Theme::accent_primary(), 0.15)))
                        .hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.5)))
                        .child(div().size(px(40.0)).rounded_full().flex().items_center().justify_center()
                            .border_2().border_color(if selected { Theme::accent_primary() } else { alpha(Theme::border_default(), 0.0) })
                            .child(half_split(32.0, surface, accent, selected)))
                        .child(div().flex().flex_col().items_center().gap(px(2.0))
                            .child(div().text_size(px(10.0)).line_height(px(10.0)).font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(if selected { Theme::accent_primary_text() } else { Theme::text_secondary() }).child(tr(mode_key)))
                            .child(div().text_size(px(9.0)).line_height(px(9.0))
                                .text_color(if selected { alpha(Theme::accent_primary_text(), 0.6) } else { Theme::text_muted() }).child(tr(intensity_key))))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.settings_set_appearance(cx, |d| {
                                d.theme = "custom".to_owned(); d.color_mode = mode.to_owned(); d.color_intensity = intensity.to_owned();
                            });
                        })),
                );
            }
            rows.push(div().w_full().flex().flex_col().gap(px(12.0)).px(px(16.0)).py(px(12.0)).bg(Theme::accent_subtle())
                .child(Slider::new("theme-accent-hue", hue).range(0.0, 360.0).step(1.0).rainbow(Theme::hue_stops())
                    .on_change(cx.listener(|this, value: &f32, _, cx| {
                        let hue = *value;
                        this.settings_set_appearance(cx, move |d| { d.theme = "custom".to_owned(); d.accent_color = Some(format!("{hue:.0}")); });
                    })))
                .child(swatches)
                .into_any_element());
            rows.push(div().w_full().px(px(16.0)).pb(px(12.0)).pt(px(0.0)).bg(Theme::accent_subtle()).child(live_preview()).into_any_element());
        }
        let inner = list_frame(rows).mx(px(4.0)).mb(px(4.0)).w_auto();
        div().mt(px(16.0)).w_full().flex().flex_col().rounded(px(16.0)).border_2()
            .border_color(alpha(Theme::accent_primary(), if has_nexus { 0.5 } else { 0.3 }))
            .bg(alpha(Theme::accent_subtle(), if has_nexus { 0.3 } else { 0.25 }))
            .child(header).child(desc).child(inner)
            .into_any_element()
    }

    /// Applies an edit of the Appearance draft: live preview, dirty flag, repaint.
    fn settings_set_appearance(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut AppearanceDraft)) {
        if let Some(state) = self.settings.as_mut() {
            edit(&mut state.appearance);
        }
        self.apply_appearance_draft(cx);
        self.settings_recompute_dirty();
        cx.notify();
    }
}

/// The web's `conic-gradient(from 180deg, surface 0 50%, accent 50% 100%)`: a disc, left half the surface, right half the accent.
fn half_split(size: f32, surface: gpui::Rgba, accent: gpui::Rgba, _selected: bool) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let centre = bounds.center();
            let r = px(size / 2.0);
            let top = gpui::point(centre.x, centre.y - r);
            let bottom = gpui::point(centre.x, centre.y + r);
            for (colour, sweep) in [(surface, false), (accent, true)] {
                let mut path = gpui::PathBuilder::fill();
                path.move_to(top);
                path.arc_to(gpui::point(r, r), px(0.0), false, sweep, bottom);
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, colour);
                }
            }
            // a hairline around the disc, like the web's `ring-1 ring-border-default`
            let mut ring = gpui::PathBuilder::stroke(px(1.0));
            ring.move_to(top);
            ring.arc_to(gpui::point(r, r), px(0.0), false, true, bottom);
            ring.arc_to(gpui::point(r, r), px(0.0), false, true, top);
            if let Ok(path) = ring.build() {
                window.paint_path(path, alpha(Theme::border_default(), 0.9));
            }
        },
    )
    .size(px(size))
}

/// The web's tiny fake window under the swatches, drawn with the colours of the theme that is applied right now.
fn live_preview() -> AnyElement {
    let bar = |w: f32, h: f32, colour: gpui::Rgba| div().w(px(w)).h(px(h)).rounded(px(2.0)).bg(colour);
    let dot = || div().size(px(6.0)).rounded_full().bg(Theme::border_strong());
    div().w_full().rounded(px(8.0)).border_1().border_color(Theme::border_default()).overflow_hidden().flex().flex_col()
        .child(div().h(px(24.0)).px(px(8.0)).flex().items_center().gap(px(6.0)).bg(Theme::surface_overlay())
            .border_b_1().border_color(Theme::border_default())
            .child(dot()).child(dot()).child(dot()).child(div().flex_1()).child(bar(40.0, 8.0, Theme::surface_inset())))
        .child(div().p(px(8.0)).flex().gap(px(8.0)).bg(Theme::surface_base())
            .child(div().w(px(56.0)).flex_none().flex().flex_col().gap(px(4.0))
                .child(bar(56.0, 6.0, Theme::surface_overlay()))
                .child(bar(42.0, 6.0, Theme::surface_overlay()))
                .child(bar(56.0, 6.0, Theme::accent_subtle())))
            .child(div().flex_1().flex().flex_col().gap(px(4.0))
                .child(div().flex().items_center().gap(px(4.0))
                    .child(div().size(px(12.0)).rounded_full().bg(Theme::accent_primary()))
                    .child(bar(40.0, 6.0, Theme::text_secondary()))
                    .child(bar(20.0, 4.0, Theme::text_muted())))
                .child(bar(260.0, 6.0, alpha(Theme::text_tertiary(), 0.2)).max_w_full())
                .child(bar(200.0, 6.0, alpha(Theme::text_tertiary(), 0.2)).max_w_full())
                .child(div().mt(px(2.0)).flex().items_center().gap(px(4.0))
                    .child(div().px(px(6.0)).py(px(2.0)).rounded(px(4.0)).bg(Theme::accent_primary()).text_size(px(8.0)).text_color(Theme::text_on_accent()).child(tr("appearance.previewButton")))
                    .child(div().px(px(6.0)).py(px(2.0)).rounded(px(4.0)).bg(Theme::accent_subtle()).text_size(px(8.0)).text_color(Theme::accent_primary_text()).child(tr("appearance.previewLabel")))
                    .child(div().px(px(6.0)).py(px(2.0)).rounded(px(4.0)).border_1().border_color(Theme::border_default()).text_size(px(8.0)).text_color(Theme::text_muted()).child(tr("appearance.previewCancel"))))))
        .into_any_element()
}
