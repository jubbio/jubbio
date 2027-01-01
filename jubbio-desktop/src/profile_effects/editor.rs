//! The two profile sections share a draft. Nexus previews never enter the save payload.
use super::{
    enabled,
    model::{HoverTarget, FREE, SETS},
    render::{mini_with_corners, sample},
    Choices, Editor,
};
use crate::{
    home::HomeView,
    i18n::{tr, tr_dynamic},
    theme::{alpha, inter, Theme},
    ui::{action_icons, icon, Button, ButtonSize, ButtonVariant, IconButton},
};
use gpui::{div, img, prelude::*, px, AnyElement, Context, Corners, FontWeight, SharedString};
use std::sync::Arc;

const TABS: [(&str, &str, f32); 4] = [
    ("sets", "icons/solar-layers-bold-duotone.svg", 1.),
    ("mini_background", "icons/solar-gallery-bold-duotone.svg", 1.45),
    ("avatar_effect", "icons/solar-user-circle-bold-duotone.svg", 1.),
    ("profile_effect", "icons/solar-stars-bold-duotone.svg", 1.),
];

fn label(key: &str) -> &'static str {
    tr_dynamic(&format!("profile.effects.{key}"))
}

fn button(id: &'static str, text: &'static str) -> Button {
    Button::new(id, text)
        .variant(ButtonVariant::Outline)
        .size(ButtonSize::Sm)
}

struct Portrait {
    name: String,
    username: String,
    avatar: Option<String>,
    upload: Option<Arc<gpui::RenderImage>>,
}

impl Portrait {
    fn sample(
        &self,
        home: &mut HomeView,
        choices: Choices,
        size: f32,
        play: bool,
        cx: &mut Context<HomeView>,
    ) -> gpui::Div {
        let face = if let Some(image) = self.upload.clone() {
            img(image)
                .size(px(size))
                .rounded_full()
                .object_fit(gpui::ObjectFit::Cover)
                .into_any_element()
        } else if let Some(url) = &self.avatar {
            home.avatar(Some(url), &self.name, size, 14., cx)
        } else {
            div()
                .size(px(size))
                .rounded_full()
                .bg(Theme::surface_inset())
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(14.))
                .font(inter(FontWeight::SEMIBOLD))
                .text_color(Theme::text_secondary())
                .child(self.name.chars().take(1).collect::<String>().to_uppercase())
                .into_any_element()
        };
        div()
            .relative()
            .flex_none()
            .size(px(size))
            .child(face)
            .children(super::render::sample_frame(choices, size, play))
    }
}

fn marker(trying: bool, selected: bool, set: bool) -> gpui::Div {
    let (glyph, color, bg) = if trying {
        (action_icons::PREVIEW, gpui::rgb(0xffffff), gpui::rgb(0x7c3aed))
    } else if selected {
        (action_icons::CHECK, Theme::text_on_accent(), Theme::accent_primary())
    } else {
        (action_icons::LOCK, gpui::rgb(0xffffff), alpha(gpui::rgb(0), 0.7))
    };
    div()
        .absolute()
        .top(px(6.))
        .right(px(6.))
        .h(px(20.))
        .min_w(px(20.))
        .max_w(gpui::relative(0.90))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(bg)
        .text_color(color)
        .child(icon(
            glyph,
            if selected {
                16.
            } else if trying {
                14.
            } else {
                12.
            },
            color,
        ))
        .when(set && !selected, |pill| {
            pill.px(px(6.)).gap(px(4.)).child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(10.))
                    .font(inter(FontWeight::SEMIBOLD))
                    .child(if trying { tr("profile.preview") } else { "Nexus" }),
            )
        })
}

impl HomeView {
    pub(crate) fn profile_sync_effect_access(&mut self) {
        let nexus = self.has_nexus();
        if let Some(profile) = self.settings.as_mut().and_then(|s| s.profile.as_mut()) {
            profile.effects.sync_access(nexus);
        }
    }

    fn edit_effects(&mut self, cx: &mut Context<Self>, update: impl FnOnce(&mut Editor)) {
        if let Some(profile) = self
            .settings
            .as_mut()
            .filter(|s| !s.saving)
            .and_then(|s| s.profile.as_mut())
        {
            update(&mut profile.effects);
            cx.notify();
        }
    }

    pub(crate) fn profile_effects_editor(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(draft) = self.settings.as_ref().and_then(|s| s.profile.as_ref()) else {
            return div().into_any_element();
        };
        let Some(me) = self.data().map(|d| &d.me) else {
            return div().into_any_element();
        };
        let typed = draft.display_name.read(cx).text().trim().to_owned();
        let portrait = Portrait {
            name: if typed.is_empty() { me.username.clone() } else { typed },
            username: me.username.clone(),
            avatar: me.avatar_url.clone().filter(|_| !draft.avatar_removed),
            upload: draft.avatar_preview.clone(),
        };
        let user_id = me.id;
        let edit = draft.effects.clone();
        let saved = crate::name_style::effects(user_id);
        let current = edit.current(saved);
        let preview = edit.preview(saved);
        let tab = edit.tab;
        let active = tab.map_or(0, |n| n + 1);
        let field = tab.unwrap_or(2);
        let is_set = tab.is_none();
        let nexus = self.has_nexus();
        let show = enabled();
        let inline = !self.settings_profile_columns();
        let body = crate::ui::setting_panel::body_width(self.viewport_w).min(848.);
        let width = if inline {
            body
        } else {
            (body - crate::user_settings_profile::PREVIEW_WIDTH - 32.).max(1.)
        };
        let title = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(16.))
            .line_height(px(22.))
            .font(inter(FontWeight::SEMIBOLD))
            .text_color(Theme::text_secondary())
            .child(icon(
                "icons/solar-magic-stick-3-bold-duotone.svg",
                16.,
                Theme::text_tertiary(),
            ))
            .child(label("title"));
        let hint = |text: &'static str| {
            div()
                .text_size(px(13.))
                .line_height(px(20.))
                .text_color(Theme::text_tertiary())
                .child(text)
        };
        if !show && !edit.expanded {
            return div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(16.))
                .child(
                    div()
                        .flex_1()
                        .child(title)
                        .child(hint(tr("settings.profileEffectsHidden"))),
                )
                .child(
                    button("fx-open", tr("common.edit"))
                        .on_click(cx.listener(|this, _, _, cx| this.edit_effects(cx, |e| e.expanded = true))),
                )
                .into_any_element();
        }

        let can_clear = tab.map_or_else(|| current.0.iter().any(Option::is_some), |i| current.0[i].is_some());
        let controls = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .when(
                show && field == 2 && preview.0[2].is_some() && crate::navigation::animations_enabled(),
                |row| {
                    row.child(
                        IconButton::new("fx-replay", "icons/solar-restart-bold-duotone.svg")
                            .tooltip(label("replay"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.edit_effects(cx, |e| e.replay = e.replay.wrapping_add(1))
                            }))
                            .into_div()
                            .border_1()
                            .border_color(Theme::border_default())
                            .bg(alpha(Theme::surface_inset(), 0.4)),
                    )
                },
            )
            .child(
                if edit.trial.is_some() {
                    button("fx-cancel-trial", label("closePreview"))
                        .icon("icons/lucide-x.svg")
                        .on_click(cx.listener(|this, _, _, cx| this.edit_effects(cx, |e| e.trial = None)))
                } else {
                    button(
                        "fx-clear",
                        if is_set {
                            label("clearAll")
                        } else {
                            tr("profile.remove")
                        },
                    )
                    .icon(action_icons::REMOVE)
                    .disabled(!can_clear)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if can_clear {
                            this.edit_effects(cx, |e| e.choose(saved, None, nexus));
                        }
                    }))
                }
                .into_div()
                .text_size(px(12.)),
            );
        let mut tabs = div()
            .w_full()
            .flex()
            .gap(px(4.))
            .border_b_1()
            .border_color(Theme::border_default());
        for (n, (key, glyph, weight)) in TABS.into_iter().enumerate() {
            let color = if n == active {
                Theme::accent_primary_text()
            } else {
                Theme::text_tertiary()
            };
            tabs = tabs.child(
                jubbio_ui::focus::tabbable(div().id(("profile-effect-tab", n)))
                    .debug_selector(move || format!("profile-effect-tab-{n}"))
                    .min_w_0()
                    .w(gpui::relative(weight / 4.45))
                    .min_h(px(40.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.))
                    .py(px(6.))
                    .cursor_pointer()
                    .border_b_2()
                    .border_color(if n == active {
                        Theme::accent_primary()
                    } else {
                        alpha(color, 0.)
                    })
                    .font(inter(FontWeight::SEMIBOLD))
                    .text_size(px(if width >= 440. { 13. } else { 12. }))
                    .text_color(color)
                    .when(n != active, |d| d.hover(|s| s.text_color(Theme::text_primary())))
                    .when(width >= 440., |d| d.child(icon(glyph, 16., color)))
                    .child(div().min_w_0().text_center().child(label(key)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if n != active {
                            this.edit_effects(cx, |e| e.select_tab(n.checked_sub(1)));
                        }
                    })),
            );
        }
        let mut page = div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .min_h(px(32.))
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap(px(8.))
                            .child(title)
                            .child(controls),
                    )
                    .child(tabs),
            )
            .child(hint(if show {
                label(&format!("{}Hint", TABS[active].0))
            } else {
                tr("settings.profileEffectsHidden")
            }));
        if show && (is_set || field == 0) {
            let face = portrait.sample(self, preview, 32., true, cx);
            page = page.child(
                div()
                    .id("profile-effects-row")
                    .relative()
                    .w_full()
                    .h(px(58.))
                    .flex_none()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(Theme::border_default())
                    .bg(Theme::surface_base())
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .px(px(16.))
                    .children(mini_with_corners(
                        preview,
                        56.,
                        false,
                        edit.hovered == Some(HoverTarget::Member),
                        Corners::all(px(11.)),
                    ))
                    .child(
                        face.child(
                            div()
                                .absolute()
                                .bottom(px(-2.))
                                .right(px(-2.))
                                .rounded_full()
                                .size(px(12.))
                                .border_2()
                                .border_color(Theme::surface_base())
                                .bg(Theme::status_success()),
                        ),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .max_w(gpui::relative(0.56))
                            .child(
                                div()
                                    .truncate()
                                    .font(inter(FontWeight::SEMIBOLD))
                                    .text_size(px(14.))
                                    .line_height(px(20.))
                                    .text_color(Theme::text_primary())
                                    .child(crate::name_style::name(
                                        user_id,
                                        SharedString::from(portrait.name.clone()),
                                    )),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.))
                                    .line_height(px(16.))
                                    .text_color(Theme::text_tertiary())
                                    .child(format!("@{}", portrait.username)),
                            ),
                    )
                    .on_hover(cx.listener(|this, over: &bool, _, cx| {
                        this.edit_effects(cx, |e| e.hover(HoverTarget::Member, *over))
                    })),
            );
        }
        let columns = if width >= 480. && matches!(tab, Some(1 | 2)) {
            5
        } else {
            2
        };
        let tile_width = (width - (columns - 1) as f32 * 10.) / columns as f32 - 2.;
        let mut grid = div().w_full().grid().grid_cols(columns).gap(px(10.));
        for (i, set) in SETS.iter().enumerate() {
            let choices = Choices([Some(i); 3]);
            let locked = !nexus && i >= FREE;
            let selected = if is_set {
                current == choices
            } else {
                current.0[field] == Some(i)
            };
            let trying = edit.trial.is_some() && preview.0[field] == Some(i);
            let hovered = edit.hovered == Some(HoverTarget::Option(i));
            let play = show && hovered;
            let border = if trying {
                gpui::rgb(0xa78bfa)
            } else if selected {
                Theme::accent_primary()
            } else if hovered {
                Theme::border_strong()
            } else {
                Theme::border_default()
            };
            let name = div()
                .min_w_0()
                .text_size(px(12.))
                .line_height(px(15.))
                .font(inter(FontWeight::SEMIBOLD))
                .text_color(if selected {
                    Theme::accent_primary_text()
                } else {
                    Theme::text_secondary()
                })
                .child(label(set[field]));
            let mut tile = jubbio_ui::focus::tabbable(div().id(("profile-effect", i)))
                .debug_selector(move || format!("profile-effect-{i}"))
                .relative()
                .min_w_0()
                .cursor_pointer()
                .rounded(px(12.))
                .border_1()
                .border_color(border)
                .bg(if hovered {
                    Theme::interactive_hover()
                } else {
                    alpha(Theme::surface_inset(), 0.4)
                })
                .flex()
                .flex_col()
                .items_center();
            if field == 2 {
                let h = tile_width * if is_set { 0.4 } else { 2. / 3. };
                tile = tile.child(sample(i, tile_width, h, play));
            } else if field == 1 {
                tile = tile.child(portrait.sample(self, choices, 48., play, cx).mt(px(24.)).mb(px(14.)));
            }
            let mut caption = div()
                .relative()
                .w_full()
                .min_w_0()
                .flex_grow()
                .flex()
                .items_center()
                .py(px(6.))
                .rounded_b(px(11.))
                .when(selected, |d| d.bg(Theme::accent_subtle()));
            if is_set {
                let wide = width >= 440.;
                caption = caption
                    .min_h(px(40.))
                    .pl(px(if wide { 16. } else { 12. }))
                    .pr(px(6.))
                    .gap(px(if wide { 12. } else { 10. }))
                    .bg(Theme::surface_raised())
                    .children(
                        mini_with_corners(choices, 40., false, play, bottom_corners())
                            .map(|art| art.when(!wide, |d| d.opacity(0.6))),
                    )
                    .child(
                        portrait
                            .sample(self, choices, if wide { 32. } else { 28. }, play, cx)
                            .mt(px(-16.)),
                    )
                    .child(name);
            } else if field == 0 {
                caption = caption
                    .min_h(px(64.))
                    .rounded(px(11.))
                    .pl(px(12.))
                    .pr(gpui::relative(0.38))
                    .children(mini_with_corners(choices, 64., false, play, Corners::all(px(11.))))
                    .child(name);
            } else {
                caption = caption
                    .min_h(px(32.))
                    .justify_center()
                    .px(px(4.))
                    .child(name.text_center());
            }
            grid = grid.child(
                tile.child(caption)
                    .when(selected || trying, |d| {
                        d.child(
                            div()
                                .absolute()
                                .inset_0()
                                .border_1()
                                .rounded(px(11.))
                                .border_color(border),
                        )
                    })
                    .when(locked || selected || trying, |d| {
                        d.child(marker(trying, selected, is_set))
                    })
                    .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                        this.edit_effects(cx, |e| e.hover(HoverTarget::Option(i), *over))
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let nexus = this.has_nexus();
                        this.edit_effects(cx, |e| e.choose(saved, Some(i), nexus))
                    })),
            );
        }

        if show && inline && field != 0 {
            let card = div()
                .w_full()
                .flex()
                .justify_center()
                .py(px(8.))
                .rounded(px(16.))
                .bg(alpha(Theme::surface_base(), 0.95))
                .block_mouse_except_scroll()
                .child(div().w_full().max_w(px(320.)).child(self.profile_preview_card(cx)));
            if self.viewport_h >= 480. {
                use jubbio_ui::sticky::{row_probe, StickyColumn};
                use std::{cell::Cell, rc::Rc};
                let scroll = self.settings.as_ref().unwrap().content_scroll.clone();
                let height = window.use_keyed_state("profile-fx-grid-height", cx, |_, _| Rc::new(Cell::new(0.)));
                let height = height.read(cx).clone();
                // Paint the sticky card last, keeping the tiles underneath it out of hit testing.
                let preview = StickyColumn::new(card, scroll, 0., height.clone(), Rc::new(Cell::new(0.)));
                page = page.child(
                    div()
                        .relative()
                        .w_full()
                        .flex()
                        .flex_col_reverse()
                        .gap(px(12.))
                        .child(row_probe(height))
                        .child(grid)
                        .child(preview),
                );
            } else {
                page = page.child(card).child(grid);
            }
        } else {
            page = page.child(grid);
        }
        if !nexus {
            let trial = edit.trial.and_then(|selection| selection.0[field]);
            let status = if let Some(i) = trial {
                crate::i18n::format("profile.effects.trying", &[("name", label(SETS[i][field]))])
            } else {
                crate::i18n::format(
                    "profile.effects.access",
                    &[("free", &FREE.to_string()), ("nexus", &(SETS.len() - FREE).to_string())],
                )
            };
            page = page.child(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .px(px(12.))
                    .py(px(10.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(Theme::border_subtle())
                    .bg(alpha(Theme::surface_inset(), 0.3))
                    .child(if trial.is_some() {
                        icon(action_icons::PREVIEW, 16., gpui::rgb(0xa78bfa))
                    } else {
                        icon("icons/solar-crown-bold-duotone.svg", 16., Theme::text_tertiary())
                    })
                    .child(
                        div()
                            .min_w(px(112.))
                            .flex_1()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(Theme::text_secondary())
                            .child(status),
                    )
                    .child(
                        jubbio_ui::focus::tabbable(Button::frame("fx-nexus"))
                            .rounded_full()
                            .min_h(px(32.))
                            .px(px(12.))
                            .gap(px(6.))
                            .bg(Theme::accent_primary())
                            .cursor_pointer()
                            .hover(|s| s.bg(crate::theme::mix(Theme::accent_primary(), gpui::rgb(0xffffff), 0.1)))
                            .text_size(px(12.))
                            .font(inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_on_accent())
                            .child(icon(action_icons::LOCK, 12., Theme::text_on_accent()))
                            .child(tr("profile.unlockWithNexus"))
                            .on_click(cx.listener(|this, _, _, cx| this.open_nexus_by_user(cx))),
                    ),
            );
        }
        page.into_any_element()
    }
}

fn bottom_corners() -> Corners<gpui::Pixels> {
    Corners {
        bottom_left: px(11.),
        bottom_right: px(11.),
        ..Corners::default()
    }
}
