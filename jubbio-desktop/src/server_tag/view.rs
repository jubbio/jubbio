use super::{
    api::{self, Settings, Style},
    badge_with_tint,
    editor::{hsv, lock_title, Action},
    preview::{self, Frame},
    Editor,
};
use crate::{
    home::HomeView,
    i18n::{format, tr, tr_dynamic},
    theme::{alpha, inter, Theme},
    ui::{icon, Input, SimpleTooltip},
};
use gpui::{div, prelude::*, px, relative, rgb, AnyElement, Context, Div, FontWeight, SharedString};
use jubbio_ui::{Button, ButtonSize, ButtonVariant};

const TAG_ICON: &str = "icons/solar-tag-bold-duotone.svg";
fn row(gap: f32) -> Div {
    div().flex().items_center().gap(px(gap))
}
fn column(gap: f32) -> Div {
    div().flex().flex_col().min_w_0().gap(px(gap))
}
fn label(key: &'static str) -> Div {
    div()
        .text_size(px(14.))
        .line_height(px(20.))
        .text_color(Theme::text_primary())
        .font(inter(FontWeight::SEMIBOLD))
        .child(tr(key))
}
fn header(saved: &Settings) -> Div {
    let tint = if saved.locked() {
        Theme::text_secondary()
    } else {
        Theme::accent_primary_text()
    };
    column(6.)
        .child(
            row(10.)
                .flex_wrap()
                .child(icon(TAG_ICON, 20., Theme::accent_primary_text()))
                .child(
                    div()
                        .text_size(px(20.))
                        .line_height(px(28.))
                        .text_color(Theme::text_primary())
                        .font(inter(FontWeight::BOLD))
                        .child(tr("serverTag.title")),
                )
                .when(saved.has_design(), |s| {
                    s.child(
                        row(6.)
                            .rounded_full()
                            .px(px(10.))
                            .py(px(4.))
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .font(inter(FontWeight::SEMIBOLD))
                            .text_color(tint)
                            .bg(alpha(tint, 0.10))
                            .child(div().size(px(6.)).rounded_full().bg(tint))
                            .child(tr(if saved.locked() {
                                "serverTag.paused"
                            } else {
                                "serverTag.active"
                            })),
                    )
                }),
        )
        .child(
            div()
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(Theme::text_tertiary())
                .child(tr("serverTag.subtitle")),
        )
}

impl HomeView {
    fn tag_preview_card(&mut self, mut style: Style, frame: Frame, compact: bool, cx: &mut Context<Self>) -> Div {
        if !style.valid() {
            style.tag = "JUB".into();
        }
        let me = self.data().map(|d| &d.me);
        let name = me
            .map(|m| {
                m.display_name
                    .clone()
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| m.username.clone())
            })
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "Jubbio".into());
        let url = me.and_then(|m| m.avatar_url.clone()).filter(|s| !s.is_empty());
        let avatar = row(0.)
            .justify_center()
            .size(px(44.))
            .flex_none()
            .rounded_full()
            .overflow_hidden()
            .bg(alpha(Theme::accent_primary(), 0.15))
            .text_color(Theme::accent_primary_text())
            .text_size(px(18.))
            .font(inter(FontWeight::SEMIBOLD));
        let avatar = if let Some(image) = url.as_deref().and_then(|u| self.images.get_cover(u, 44, 44, cx)) {
            avatar.child(
                crate::media::picture(image, "tag-preview-avatar".to_owned())
                    .size_full()
                    .rounded_full(),
            )
        } else {
            avatar.child(name.chars().next().unwrap_or('J').to_uppercase().to_string())
        };
        let tint = frame.tint;
        let scale = if compact { 0.75 } else { 1. };
        let size = 56. * scale;
        let glyph = size * (0.75 + 0.25 * frame.reveal);
        let mut art = div()
            .absolute()
            .top(relative(0.5))
            .right(relative(0.14))
            .size(px(0.))
            .child(
                icon(style.icon(), glyph, tint)
                    .absolute()
                    .opacity(frame.reveal)
                    .left(px(-glyph / 2.))
                    .top(px(-glyph / 2.)),
            );
        for (x, y, d) in [(-1.50, -0.68, 18.), (1., 0.19, 14.)] {
            art = art.child(
                div()
                    .absolute()
                    .left(px(x * size))
                    .top(px(y * size))
                    .text_size(px(d))
                    .line_height(px(d))
                    .text_color(tint)
                    .child("✦"),
            );
        }
        column(12.)
            .relative()
            .w_full()
            .flex_none()
            .overflow_hidden()
            .rounded(px(preview::RADIUS as f32))
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_raised())
            .py(px(20.))
            .px(px(if compact { 16. } else { 24. }))
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| preview::paint(bounds, frame, scale, window),
                )
                .absolute()
                .inset_0(),
            )
            .child(art)
            .child(
                row(6.)
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .font(inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .child(icon("icons/solar-eye-bold-duotone.svg", 16., Theme::text_secondary()))
                    .child(tr("serverTag.preview")),
            )
            .child(
                row(12.).min_w_0().max_w(relative(0.70)).child(avatar).child(
                    row(6.)
                        .min_w_0()
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(px(16.))
                                .line_height(px(22.))
                                .text_color(Theme::text_primary())
                                .font(inter(FontWeight::SEMIBOLD))
                                .child(name),
                        )
                        .child(badge_with_tint(&style, tint)),
                ),
            )
    }

    pub(super) fn tag_editor_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let compact = self.viewport_w < 840.;
        let stacked = self.viewport_w < 1010.;
        let editor = self.tag_editor_mut().unwrap();
        let style = editor.draft.clone();
        let motion = editor
            .motion
            .get_or_insert_with(|| preview::Motion::new(&style, crate::navigation::animations_enabled()));
        let frame = motion.sample(&style, cx.background_executor().now());
        let preview = self.tag_preview_card(style, frame, compact, cx);
        let state = self.server_settings.as_ref().unwrap();
        let editor = state.server_tag.as_ref().unwrap();
        let saved = editor.saved.as_ref().unwrap();
        let frozen = editor.saving || editor.confirm.is_some();
        let invalid = !editor.draft.tag.is_empty() && !editor.draft.valid();
        let counter = div()
            .text_size(px(12.))
            .text_color(Theme::text_tertiary())
            .child(format!("{} / 4", editor.draft.tag.chars().count()));
        let mut field = Input::new("tag-text")
            .height(44.)
            .invalid(invalid)
            .right(counter)
            .borderless();
        if let Some(input) = editor.text.as_ref().filter(|_| !frozen) {
            let focus = input.clone();
            field = field
                .child(input.clone())
                .on_press(move |_, window, cx| focus.read(cx).focus(window));
        } else {
            field = field.child(editor.draft.tag.clone());
        }
        let text = column(8.)
            .when(!stacked, |s| s.flex_1())
            .child(label("serverTag.text"))
            .child(
                div()
                    .rounded(px(12.))
                    .overflow_hidden()
                    .border_1()
                    .border_color(if invalid {
                        Theme::text_danger()
                    } else {
                        Theme::border_strong()
                    })
                    .bg(Theme::surface_raised())
                    .child(field),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(if invalid {
                        Theme::text_danger()
                    } else {
                        Theme::text_tertiary()
                    })
                    .child(tr("serverTag.rules")),
            );
        let controls = column(20.)
            .when(frozen, |s| s.opacity(0.70))
            .child(
                div()
                    .flex()
                    .when(stacked, |s| s.flex_col())
                    .gap(px(if stacked { 20. } else { 36. }))
                    .child(text)
                    .child(colors(editor, compact, cx)),
            )
            .child(
                column(10.)
                    .child(label("serverTag.jubbioBadges"))
                    .child(icons(editor, compact, frame.tint, cx)),
            );
        column(24.)
            .w_full()
            .max_w(px(768.))
            .mx_auto()
            .pb(px(24.))
            .text_size(px(14.))
            .line_height(px(20.))
            .text_color(Theme::text_primary())
            .child(header(saved))
            .child(preview)
            .child(controls)
            .when(saved.locked() && editor.confirm != Some(Action::Disable), |s| {
                s.child(tier_lock(saved, state.guild_id.clone(), compact, cx))
            })
            .when(!saved.locked() || saved.has_design(), |s| {
                s.child(footer(editor, saved, cx))
            })
            .into_any_element()
    }
    pub(crate) fn server_tag_fuel_link(&self, guild: String, cx: &mut Context<Self>) -> AnyElement {
        if !self
            .resolved_guild_access(&guild)
            .has(crate::permissions::ADMINISTRATOR)
        {
            return div().into_any_element();
        }
        row(16.)
            .id("fuel-server-tag")
            .w_full()
            .mb(px(40.))
            .rounded(px(12.))
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_raised())
            .p(px(16.))
            .cursor_pointer()
            .hover(|s| s.bg(Theme::surface_overlay()))
            .child(icon(TAG_ICON, 24., Theme::accent_primary_text()))
            .child(
                column(2.).flex_1().child(label("serverTag.title")).child(
                    div()
                        .text_size(px(14.))
                        .text_color(Theme::text_muted())
                        .child(tr("serverTag.about")),
                ),
            )
            .child(icon("icons/solar-alt-arrow-right-linear.svg", 16., Theme::text_muted()))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.close_guild_action(cx);
                if this.server_settings.is_none() {
                    this.open_server_settings(guild.clone(), cx);
                }
                this.select_server_tab("server-tag", cx);
            }))
            .into_any_element()
    }
}

fn colors(editor: &Editor, compact: bool, cx: &mut Context<HomeView>) -> Div {
    let mut swatches = row(if compact { 3. } else { 4. }).min_h(px(44.)).flex_wrap();
    let current = editor.draft.tint();
    let size = if compact { 24. } else { 28. };
    for color in api::COLORS {
        let selected = current == color;
        swatches = swatches.child(
            row(0.)
                .id(("tag-color", color as u64))
                .justify_center()
                .size(px(size + 8.))
                .rounded_full()
                .border_2()
                .border_color(if selected { rgb(color) } else { alpha(rgb(color), 0.) })
                .cursor_pointer()
                .hover(move |s| s.border_color(alpha(rgb(color), 0.75)))
                .child(
                    row(0.)
                        .justify_center()
                        .size(px(size))
                        .rounded_full()
                        .bg(rgb(color))
                        .when(selected, |s| s.child(icon("icons/lucide-check.svg", 16., rgb(0)))),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(e) = this.editable_tag() {
                        e.draft.color = format!("#{color:06x}");
                        e.hex = None;
                        cx.notify();
                    }
                })),
        );
    }
    let custom = !api::COLORS.contains(&current);
    swatches = swatches.child(
        row(0.)
            .id("tag-custom-color")
            .size(px(size + 8.))
            .justify_center()
            .rounded_full()
            .border_2()
            .border_color(if custom { rgb(current) } else { alpha(rgb(current), 0.) })
            .cursor_pointer()
            .child(
                row(0.)
                    .size(px(size + 2.))
                    .justify_center()
                    .rounded_full()
                    .bg(Theme::surface_overlay())
                    .border_1()
                    .border_color(Theme::border_strong())
                    .child(icon("icons/solar-palette-bold-duotone.svg", 16., Theme::text_primary())),
            )
            .on_click(cx.listener(|this, _, _, cx| this.custom_tag_color(cx)))
            .simple_tooltip("tag-color-tooltip", tr("serverTag.customColor")),
    );
    let mut group = column(8.).child(label("serverTag.color")).child(swatches);
    if let Some(input) = editor.hex.clone() {
        let (_, s, v) = hsv(current);
        let view = cx.entity().downgrade();
        group = group.child(
            div()
                .w(px(272.))
                .p(px(12.))
                .rounded(px(12.))
                .bg(Theme::surface_raised())
                .border_1()
                .border_color(Theme::border_default())
                .child(
                    crate::ui::ColorPicker::new("tag-color-picker", (editor.hue, s, v))
                        .previous(rgb(current))
                        .width(248.)
                        .hex(Input::new("tag-hex").height(36.).child(input.clone()))
                        .on_change(move |(h, s, v), _, cx| {
                            let (r, g, b) = crate::ui::hsv_to_rgb(h, s, v);
                            let color = ((r * 255.).round() as u32) << 16
                                | ((g * 255.).round() as u32) << 8
                                | (b * 255.).round() as u32;
                            let _ = view.update(cx, |this, cx| {
                                if let Some(e) = this.editable_tag().filter(|e| e.hex.as_ref() == Some(&input)) {
                                    e.draft.color = format!("#{color:06x}");
                                    e.hue = h;
                                    input.update(cx, |field, cx| field.set_text(&e.draft.color, cx));
                                    cx.notify();
                                }
                            });
                        }),
                ),
        );
    }
    group
}

fn icons(editor: &Editor, compact: bool, tint: gpui::Rgba, cx: &mut Context<HomeView>) -> Div {
    let mut grid = div()
        .grid()
        .w_full()
        .grid_cols(if compact { 4 } else { 8 })
        .gap(px(if compact { 8. } else { 12. }));
    for (name, path) in api::BADGES {
        let selected = name == editor.draft.badge;
        grid = grid.child(
            row(0.)
                .id(SharedString::from(format!("tag-badge-{name}")))
                .debug_selector(move || path.to_owned())
                .h(px(52.))
                .justify_center()
                .rounded(px(12.))
                .border_1()
                .cursor_pointer()
                .border_color(if selected { tint } else { Theme::border_default() })
                .bg(if selected {
                    alpha(tint, 0.10)
                } else {
                    Theme::surface_raised()
                })
                .when(!selected, |s| {
                    s.hover(|s| s.bg(Theme::surface_overlay()).border_color(Theme::border_strong()))
                })
                .child(icon(path, 24., if selected { tint } else { Theme::text_tertiary() }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(e) = this.editable_tag() {
                        e.draft.badge = name.to_owned();
                        cx.notify();
                    }
                }))
                .simple_tooltip(
                    format!("tag-tip-{name}"),
                    tr_dynamic(&format!("serverTag.icons.{name}")),
                ),
        );
    }
    grid
}

fn tier_lock(saved: &Settings, guild: String, compact: bool, cx: &mut Context<HomeView>) -> Div {
    let target = saved.thresholds[(api::TIER - 1) as usize].max(1);
    let progress = saved.fuel_level.clamp(0, target);
    let violet = rgb(0x8b5cf6);
    let light = rgb(0xa78bfa);
    let intro = row(12.)
        .min_w_0()
        .when(!compact, |s| s.flex_1())
        .child(
            row(0.)
                .justify_center()
                .flex_none()
                .size(px(40.))
                .rounded(px(12.))
                .bg(alpha(violet, 0.15))
                .child(icon("icons/solar-lock-keyhole-bold-duotone.svg", 20., light)),
        )
        .child(
            column(2.)
                .flex_1()
                .child(
                    div()
                        .text_size(px(16.))
                        .line_height(px(24.))
                        .text_color(Theme::text_primary())
                        .font(inter(FontWeight::SEMIBOLD))
                        .child(lock_title()),
                )
                .child(format(
                    "serverTag.missing",
                    &[("amount", &(target - progress).to_string())],
                )),
        );
    let button = Button::new("tag-fuel", tr("serverTag.addFuel"))
        .size(ButtonSize::Lg)
        .icon("icons/lucide-plus.svg")
        .on_click(cx.listener(move |this, _, _, cx| this.open_guild_fuel(guild.clone(), cx)));
    column(16.)
        .debug_selector(|| "tag-locked".into())
        .border_1()
        .border_color(alpha(violet, 0.25))
        .bg(alpha(violet, 0.05))
        .rounded(px(16.))
        .p(px(if compact { 16. } else { 20. }))
        .text_color(Theme::text_secondary())
        .text_size(px(13.))
        .line_height(px(20.))
        .child(
            div()
                .flex()
                .gap(px(12.))
                .when_else(compact, |s| s.flex_col(), |s| s.items_center())
                .child(intro)
                .child(button),
        )
        .child(
            row(16.)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .rounded_full()
                        .overflow_hidden()
                        .h(px(8.))
                        .bg(Theme::surface_inset())
                        .child(
                            div()
                                .rounded_full()
                                .h_full()
                                .w(relative(progress as f32 / target as f32))
                                .bg(light),
                        ),
                )
                .child(format(
                    "serverTag.balance",
                    &[("progress", &progress.to_string()), ("target", &target.to_string())],
                )),
        )
        .when(saved.has_design(), |s| s.child(tr("serverTag.resume")))
}

fn footer(editor: &Editor, saved: &Settings, cx: &mut Context<HomeView>) -> Div {
    let disabling = editor.confirm == Some(Action::Disable);
    let remove = tr(if saved.locked() {
        "serverTag.removeDesign"
    } else {
        "serverTag.disable"
    });
    let mut body = column(16.);
    if saved.has_design() && editor.draft != saved.style && !saved.locked() && !disabling {
        body = body.child(
            div()
                .text_size(px(13.))
                .text_color(Theme::text_secondary())
                .child(tr("serverTag.updateProfiles")),
        );
    }
    let mut buttons = row(12.).flex_wrap().justify_end();
    if editor.confirm.is_some() {
        body = body.child(tr(if !disabling {
            "serverTag.confirm"
        } else if saved.locked() {
            "serverTag.confirmRemove"
        } else {
            "serverTag.confirmDisable"
        }));
        buttons = buttons
            .child(
                Button::new("tag-cancel", tr("common.cancel"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Lg)
                    .disabled(editor.saving)
                    .on_click(cx.listener(|this, _, _, cx| this.confirm_tag(None, cx))),
            )
            .child(
                Button::new("tag-apply", if disabling { remove } else { tr("serverTag.apply") })
                    .size(ButtonSize::Lg)
                    .variant(if disabling {
                        ButtonVariant::Destructive
                    } else {
                        ButtonVariant::Default
                    })
                    .disabled(editor.saving)
                    .on_click(cx.listener(|this, _, _, cx| this.save_server_tag(cx))),
            );
    } else {
        if saved.has_design() {
            buttons = buttons.child(
                div()
                    .id("tag-disable")
                    .cursor_pointer()
                    .py(px(8.))
                    .mr_auto()
                    .text_color(Theme::text_danger())
                    .child(remove)
                    .on_click(cx.listener(|this, _, _, cx| this.confirm_tag(Some(Action::Disable), cx))),
            );
        }
        if !saved.locked() {
            buttons = buttons.child(
                Button::new(
                    "tag-save",
                    tr(if saved.has_design() {
                        "serverTag.save"
                    } else {
                        "serverTag.enable"
                    }),
                )
                .size(ButtonSize::Lg)
                .disabled(!editor.can_save())
                .on_click(cx.listener(|this, _, _, cx| this.confirm_tag(Some(Action::Save), cx)))
                .into_div()
                .debug_selector(|| "tag-save".into()),
            );
        }
    }
    body.child(buttons)
}
