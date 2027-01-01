//! The sticky preview card of the Profile tab (web `ProfileSettings.tsx` `<aside>`): the themed
//! frame, the cover, the overlapping avatar with its presence badge, the custom status bubble
//! (`CustomStatusBubble.tsx`), the name, visible badges, the bio and the account creation date.
use crate::home::{Fetch, HomeView};
use crate::profile_theme::Palette;
use crate::rest::badge::{ManagedBadge, UserBadge};
use crate::theme::{alpha, tw, Theme};
use crate::ui::icon;
use gpui::{div, img, prelude::*, px, AnyElement, Context, FontWeight, SharedString};

#[derive(Clone, Copy)]
pub(crate) enum StatusSurface {
    Settings,
    Popover,
    ReadOnly,
}

impl StatusSurface {
    fn edit(self, home: &mut HomeView, window: &mut gpui::Window, cx: &mut Context<HomeView>) {
        match self {
            Self::Settings => {
                home.profile_status_edit(cx);
                if let Some(draft) = home.settings.as_ref().and_then(|settings| settings.profile.as_ref()) {
                    draft.status_input.read(cx).focus(window);
                }
            }
            Self::Popover => home.edit_popover_status(window, cx),
            Self::ReadOnly => {}
        }
    }

    fn cancel(self, home: &mut HomeView, cx: &mut Context<HomeView>) {
        match self {
            Self::Settings => home.profile_status_cancel(cx),
            Self::Popover => home.cancel_popover_status(cx),
            Self::ReadOnly => {}
        }
    }

    fn submit(self, home: &mut HomeView, cx: &mut Context<HomeView>) {
        match self {
            Self::Settings => home.profile_status_submit(cx),
            Self::Popover => home.submit_popover_status(cx),
            Self::ReadOnly => {}
        }
    }
}

fn visible_profile_badges(badges: &[ManagedBadge]) -> Vec<UserBadge> {
    badges.iter().filter(|badge| !badge.hidden).map(|badge| UserBadge {
        id: badge.id,
        name: badge.name.clone(),
        name_translations: badge.name_translations.clone(),
        description: badge.description.clone(),
        description_translations: badge.description_translations.clone(),
        icon_url: badge.icon_url.clone(),
        ..Default::default()
    }).collect()
}

impl HomeView {
    pub(crate) fn profile_preview_badges(&self, palette: &Palette) -> Option<gpui::Div> {
        let (badges, loading) = match self.settings.as_ref()?.badges.as_ref()? {
            Fetch::Loading => (Vec::new(), true),
            Fetch::Ready(badges) => (visible_profile_badges(badges), false),
            Fetch::Failed(_) => return None,
        };
        if !loading && badges.is_empty() {
            return None;
        }
        Some(div().mt(px(8.0)).child(
            crate::ui::UserBadges::new("settings-profile-preview", self.data()?.me.id, badges, loading)
                .skeleton_color(alpha(palette.inset, 0.5)),
        ))
    }

    pub(crate) fn profile_preview_cover(
        &mut self,
        banner: Option<&str>,
        upload: Option<&std::sync::Arc<gpui::RenderImage>>,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let corner = px(crate::ui::setting_panel::PREVIEW_INNER_RADIUS);
        let fallback = gpui::linear_gradient(
            135.0,
            gpui::linear_color_stop(alpha(Theme::accent_primary(), 0.4), 0.0),
            gpui::linear_color_stop(alpha(Theme::accent_primary(), 0.1), 1.0),
        );
        let picture = match upload {
            Some(image) => Some(crate::media::cover_crop(image, 16.0 / 6.0)),
            None => banner.filter(|url| url.starts_with("http"))
                .and_then(|url| self.images.get_cover_playing(url, 548, 206, true, cx)),
        };
        let mut cover = crate::user_settings_profile::banner_surface(banner, corner, fallback)
            .relative()
            .w_full()
            .overflow_hidden()
            .children(picture.map(|image| {
                crate::media::picture(image, "profile-preview-cover")
                    .absolute().inset_0().size_full().rounded_t(corner).object_fit(gpui::ObjectFit::Fill)
            }));
        cover.style().aspect_ratio = Some(16.0 / 6.0);
        cover
    }

    pub(crate) fn profile_preview_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(draft) = self.settings.as_ref().and_then(|s| s.profile.as_ref()) else {
            return div().into_any_element();
        };
        let compact = !self.settings_profile_columns();
        let theme = draft.theme.clone();
        let effect_edit = draft.effects.clone();
        let banner = draft.banner.clone();
        let (editing, status_input, status_emoji) = (draft.status_editing, draft.status_input.clone(), draft.status_emoji.clone());
        let typed_name = draft.display_name.read(cx).text().trim().to_owned();
        let bio = draft.bio.read(cx).text().trim().to_owned();
        let pronouns = draft.pronouns.read(cx).text().trim().to_owned();
        let avatar_removed = draft.avatar_removed;
        let avatar_pick = draft.avatar_preview.clone();
        let banner_pick = draft.banner_preview.clone();
        let status = self.self_custom_status();
        let Some((username, avatar_url, created, user_id)) = self.data().map(|d| {
            (
                d.me.username.clone(),
                d.me.avatar_url.clone(),
                d.me.created_at.clone().unwrap_or_default(),
                d.me.id,
            )
        }) else {
            return div().into_any_element();
        };
        let mut effects = if crate::profile_effects::enabled() {
            effect_edit.preview(crate::name_style::effects(user_id))
        } else { Default::default() };
        if draft.decorations && matches!(effect_edit.tab, Some(0 | 1)) { effects.0[2] = None; }
        let palette = Palette::new(Some(theme.as_str()).filter(|t| !t.is_empty()));
        let display = if typed_name.is_empty() { username.clone() } else { typed_name };

        let cover = self.profile_preview_cover(Some(&banner), banner_pick.as_ref(), cx);

        // ---- avatar + presence ----
        let url = if avatar_removed { None } else { avatar_url.as_deref() };
        let face = if let Some(image) = avatar_pick {
            img(image).size_full().rounded_full().object_fit(gpui::ObjectFit::Cover).into_any_element()
        } else { self.avatar(url, &display, if effects.0[1].is_some() { 68. } else { 60. }, 18.0, cx) };
        let status_value = self.status;
        let avatar = div()
            .relative()
            .flex_none()
            .child(
                div()
                    .size(px(68.0))
                    .rounded_full()
                    .when(effects.0[1].is_none(), |photo| photo.border_4())
                    .border_color(if palette.themed { alpha(palette.raised, 0.95) } else { alpha(Theme::surface_raised(), 0.95) })
                    .bg(Theme::surface_raised())
                    .shadow_lg()
                    .overflow_hidden()
                    .text_color(Theme::text_secondary())
                    .child(face),
            )
            .children(crate::profile_effects::frame(effects, 68.0, true))
            .child(
                div()
                    .absolute()
                    .bottom(px(-4.0))
                    .right(px(-2.0))
                    .rounded_full()
                    .border_3()
                    .border_color(palette.raised)
                    .bg(palette.raised)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(if matches!(status_value as i32, 1..=3) {
                        crate::ui::presence::presence_badge(status_value as i32, false, 16.0, 1.0, palette.raised)
                    } else {
                        div().size(px(16.)).rounded_full().bg(Theme::border_default()).border_1()
                            .border_color(palette.raised).into_any_element()
                    }),
            );

        // ---- custom status bubble ----
        let bubble_bg = palette.status_background();
        let bubble = (!compact).then(|| self.profile_status_bubble(
            StatusSurface::Settings,
            status.as_ref(),
            editing.then_some((status_input, status_emoji)),
            bubble_bg,
            palette.themed,
            cx,
        ));

        let name_row = div()
            .mt(px(12.0))
            .min_w_0()
            .child(
                div()
                    .truncate()
                    .text_size(px(14.0))
                    .line_height(px(19.25))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(palette.ink)
                    .child(crate::name_style::name(user_id, SharedString::from(display))),
            )
            .child(
                div()
                    .truncate()
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(palette.tertiary())
                    .child(SharedString::from(format!("@{username}"))),
            )
            .when(!compact, |row| row.children(crate::profile_theme::pronouns(Some(&pronouns), palette.ink)));
        let date = chrono::DateTime::parse_from_rfc3339(&created)
            .ok()
            .map(|d| crate::dates::date(&d.with_timezone(&chrono::Local), crate::dates::DateStyle::Short))
            .unwrap_or_else(|| crate::i18n::tr("profile.unknown").to_owned());

        let body = div()
            .relative()
            .flex()
            .flex_col()
            .child(cover)
            .child(
                div()
                    .px(px(16.0))
                    .pb(px(12.0))
                    .child(
                        div()
                            .relative()
                            .mt(px(-40.0))
                            .flex()
                            .items_start()
                            .when(effects.0[1].is_some(), |d| d.pl(px(5.)).pb(px(5.)))
                            .child(avatar)
                            .when_some(bubble, |row, bubble| row.child(
                                div().flex_1().min_w_0().mt(px(28.0))
                                    .ml(px(if effects.0[1].is_some() { 24. } else { 16. })).child(bubble),
                            )),
                    )
                    .child(name_row)
                    .when(!compact, |card| card.children(self.profile_preview_badges(&palette))),
            )
            .children((!compact && !bio.is_empty()).then(|| {
                div()
                    .px(px(16.0))
                    .pb(px(8.0))
                    .child(
                        div()
                            .max_h(px(48.0))
                            .overflow_hidden()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(palette.tertiary())
                            .child(crate::chat::text::pre_line(self, cx, "settings-profile-preview-bio", &crate::server_settings::decode_entities(&bio),
                                crate::chat::text::Style { size: 12.0, color: palette.tertiary(), link_color: Some(palette.link), ..crate::chat::text::Style::bio() }, 16.0)),
                    )
            }))
            .when(!compact, |card| card.child(
                div()
                    .px(px(16.0))
                    .pb(px(12.0))
                    .mt(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(icon("icons/solar-calendar-bold-duotone.svg", 16.0, palette.tertiary()))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .line_height(px(16.5))
                            .text_color(palette.secondary())
                            .child(SharedString::from(date)),
                    ),
            ))
            .relative()
            .children(crate::profile_effects::opening(
                effects, user_id, "preview", effect_edit.replay,
                gpui::Corners::all(px(crate::ui::setting_panel::PREVIEW_INNER_RADIUS)),
            ));
        crate::ui::setting_panel::preview_card(body, &palette)
    }

    /// `CustomStatusBubble`: the display, edit and empty states.
    pub(crate) fn profile_status_bubble(
        &mut self,
        surface: StatusSurface,
        status: Option<&serde_json::Value>,
        editor: Option<(gpui::Entity<crate::input::TextInput>, String)>,
        bubble_bg: gpui::Rgba,
        themed: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ink = if themed { tw::white() } else { Theme::text_primary() };
        let in_popover = matches!(surface, StatusSurface::Popover);
        if let Some((input, emoji)) = editor {
            let placeholder = if themed { alpha(ink, 0.5) } else { Theme::text_muted() };
            input.update(cx, |input, _| input.set_colors(ink, placeholder));
            let button = if matches!(surface, StatusSurface::Popover) { "popover-status-emoji" } else { "status-emoji-button" };
            let picture = self.profile_status_emoji(&emoji, cx);
            let clear = !crate::profile_suggestions::has_status(input.read(cx).text(), &emoji);
            let can_save = !clear || crate::profile_store::has_status_text(status);
            return div()
                .rounded(px(16.0))
                .overflow_hidden()
                .bg(bubble_bg)
                .when(in_popover, |d| d.border_1().border_color(Theme::border_subtle()))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(8.0))
                        .py(px(6.0))
                        .child(
                            div()
                                .id(button)
                                .debug_selector(move || button.into())
                                .relative()
                                .size(px(28.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(10.0))
                                .bg(alpha(Theme::surface_overlay(), 0.5))
                                .when(in_popover, |d| d.border_1().border_color(Theme::border_subtle()))
                                .cursor_pointer()
                                .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.8)))
                                .child(crate::ui::anchor::surface_probe(button))
                                .child(picture.unwrap_or_else(|| icon("icons/solar-emoji-funny-circle-bold.svg", 16.0, if themed { alpha(ink, 0.5) } else { Theme::text_muted() }).into_any_element()))
                                .on_click(cx.listener({
                                    let input = input.clone();
                                    move |this, _, _, cx| {
                                        let anchor = crate::ui::anchor::bounds(button).unwrap_or_default();
                                        let target = matches!(surface, StatusSurface::Popover).then(|| input.clone());
                                        this.open_status_emoji_picker(anchor, target, cx);
                                    }
                                })),
                        )
                        .child(div().debug_selector(|| "profile-status-entry".into()).flex_1().min_w_0().h(px(28.0)).child(input.clone()))
                        .when(!emoji.is_empty(), |d| d.child(div().id("status-remove-emoji").debug_selector(|| "status-remove-emoji".into()).cursor_pointer()
                            .child(icon("icons/lucide-x.svg", 12.0, ink))
                            .on_click(cx.listener(move |this,_,_,cx| {
                                if in_popover {
                                    if let Some((_,emoji)) = this.user_popover.as_mut().and_then(|s| s.status_editor.as_mut()) { emoji.clear(); }
                                } else if let Some(draft) = this.settings.as_mut().and_then(|s|s.profile.as_mut()) {
                                    draft.status_emoji.clear();
                                }
                                cx.notify();
                            })))),
                )
                .child(
                    div()
                        .flex()
                        .border_t_1()
                        .border_color(alpha(Theme::border_default(), 0.5))
                        .child(
                            div()
                                .id("status-cancel")
                                .flex_1()
                                .h(px(24.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(10.0))
                                .line_height(px(15.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(if themed { alpha(ink, 0.7) } else { Theme::text_secondary() })
                                .when(in_popover, |d| {
                                    d.rounded_bl(px(15.0)).border_1().border_color(Theme::border_subtle())
                                })
                                .cursor_pointer()
                                .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.4)))
                                .child(SharedString::from(crate::i18n::tr("userProfileMenu.cancel").to_owned()))
                                .on_click(cx.listener(move |this, _, _, cx| surface.cancel(this, cx))),
                        )
                        .child(
                            div()
                                .id("status-save").debug_selector(|| "status-save".into())
                                .flex_1()
                                .h(px(24.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(Theme::accent_primary())
                                .text_size(px(10.0))
                                .line_height(px(15.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::on_accent_button())
                                .when(in_popover, |d| {
                                    d.rounded_br(px(15.0)).border_1().border_color(alpha(Theme::on_accent_button(), 0.22))
                                })
                                .when(can_save, |d| d.cursor_pointer().hover(|s| s.bg(Theme::accent_primary_hover())))
                                .when(!can_save, |d| d.opacity(0.4))
                                .child(SharedString::from(crate::i18n::tr(if clear { "profileExtras.clearStatus" } else { "userProfileMenu.save" })))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if can_save && clear {
                                        if this.commit_self_custom_status(None, cx) { surface.cancel(this, cx); }
                                    } else if can_save {
                                        surface.submit(this, cx);
                                    }
                                })),
                        ),
                )
                .into_any_element();
        }
        if let Some(status) = status.filter(|s| crate::profile_store::has_status_text(Some(*s))) {
            let text = status["text"].as_str().unwrap_or_default().to_owned();
            let emoji = status["emoji"].as_str().unwrap_or_default();
            let picture = self.profile_status_emoji(emoji, cx);
            return div()
                .id("status-bubble").debug_selector(|| "status-bubble".into())
                .group("status-bubble")
                .flex()
                .items_start()
                .gap(px(8.0))
                .pl(px(12.0))
                .pr(px(6.0))
                .py(px(8.0))
                .min_h(px(40.0))
                .rounded(px(16.0))
                .bg(bubble_bg)
                .when(in_popover, |d| d.border_1().border_color(Theme::border_subtle()))
                .children(picture.map(|image| div().mt(px(2.0)).flex_none().child(image)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(13.0))
                        .line_height(px(19.5))
                        .whitespace_normal()
                        .line_clamp(3)
                        .text_color(if themed { ink } else { Theme::text_secondary() })
                        .child(SharedString::from(text)),
                )
                .when(!matches!(surface, StatusSurface::ReadOnly), |bubble| bubble.child(
                    div()
                        .flex()
                        .items_center()
                        .flex_none()
                        .rounded(px(10.0))
                        .overflow_hidden()
                        .bg(alpha(Theme::surface_inset(), 0.3))
                        .when(in_popover, |d| d.border_1().border_color(Theme::border_subtle()))
                        .opacity(0.0)
                        .group_hover("status-bubble", |s| s.opacity(1.0))
                        .child(
                            div()
                                .id("status-edit")
                                .size(px(24.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.5)))
                                .child(icon("icons/solar-pen-bold-duotone.svg", 16.0, Theme::text_primary()))
                                .on_click(cx.listener(move |this, _, window, cx| surface.edit(this, window, cx))),
                        )
                        .child(
                            div()
                                .id("status-clear")
                                .size(px(24.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(alpha(tw::red_500(), 0.15)))
                                .child(icon("icons/solar-trash-bin-trash-bold-duotone.svg", 16.0, Theme::text_primary()))
                                .on_click(cx.listener(|this, _, _, cx| { this.commit_self_custom_status(None, cx); })),
                        ),
                ))
                .into_any_element();
        }
        if matches!(surface, StatusSurface::ReadOnly) {
            return div().into_any_element();
        }
        div()
            .id("status-empty")
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .h(px(40.0))
            .w_full()
            .rounded(px(16.0))
            .bg(bubble_bg)
            .when(in_popover, |d| d.border_1().border_color(Theme::border_subtle()))
            .cursor_pointer()
            .child(icon("icons/solar-emoji-funny-circle-bold.svg", 16.0, if themed { alpha(ink, 0.6) } else { Theme::text_muted() }))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .text_size(px(13.0))
                    .line_height(px(19.5))
                    .text_color(if themed { alpha(ink, 0.6) } else { Theme::text_muted() })
                    .child(SharedString::from(crate::i18n::tr("userProfileMenu.customStatusPlaceholder").to_owned())),
            )
            .on_click(cx.listener(move |this, _, window, cx| surface.edit(this, window, cx)))
            .into_any_element()
    }

    pub(crate) fn profile_status_edit(&mut self, cx: &mut Context<Self>) {
        let (text, emoji) = self
            .self_custom_status()
            .filter(|v| v.is_object())
            .map(|v| (v["text"].as_str().unwrap_or("").to_owned(), v["emoji"].as_str().unwrap_or("").to_owned()))
            .unwrap_or_default();
        if let Some(draft) = self.settings.as_mut().and_then(|s| s.profile.as_mut()) {
            draft.status_editing = true;
            draft.status_emoji = emoji;
            let input = draft.status_input.clone();
            input.update(cx, |input, cx| input.set_text(&text, cx));
            cx.notify();
        }
    }

    pub(crate) fn profile_status_cancel(&mut self, cx: &mut Context<Self>) {
        if let Some(draft) = self.settings.as_mut().and_then(|s| s.profile.as_mut()) {
            draft.status_editing = false;
            draft.status_emoji.clear();
            self.close_status_emoji_picker(false, cx);
            cx.notify();
        }
    }

    pub(crate) fn profile_status_submit(&mut self, cx: &mut Context<Self>) {
        let Some(draft) = self.settings.as_ref().and_then(|settings| settings.profile.as_ref())
            .filter(|draft| draft.status_editing) else { return };
        let (input, emoji) = (draft.status_input.clone(), draft.status_emoji.clone());
        if self.commit_profile_status_draft(&input, &emoji, cx) {
            self.profile_status_cancel(cx);
        }
    }

    pub(crate) fn profile_status_emoji(&mut self, emoji: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        if emoji.is_empty() { return None; }
        let image = if cfg!(test) || crate::bench::requested().is_some() {
            None
        } else {
            self.images.get_fit_animated(&crate::friends::status::emoji_url(emoji), 16, cx)
        };
        let picture = if let Some(image) = image {
            crate::media::picture(image, "profile-status-emoji").size(px(16.)).object_fit(gpui::ObjectFit::Contain)
                .into_any_element()
        } else if emoji.starts_with("<:") || emoji.starts_with("<a:") {
            icon("icons/solar-emoji-funny-circle-bold.svg", 16., Theme::text_secondary()).into_any_element()
        } else {
            // Keep an emoji-only status readable while the CDN artwork loads.
            use unicode_segmentation::UnicodeSegmentation;
            div().text_size(px(14.)).line_height(px(16.)).whitespace_nowrap()
                .child(emoji.graphemes(true).next().unwrap_or_default().to_owned()).into_any_element()
        };
        Some(div().size(px(16.)).flex_none().flex().items_center().justify_center().child(picture).into_any_element())
    }
}

#[cfg(test)]
mod badge_tests {
    use super::*;

    #[test]
    fn preview_only_shows_visible_badges_in_profile_order() {
        let mut badges = [
            ManagedBadge { id: 3, icon_url: Some("badge.svg".into()), ..Default::default() },
            ManagedBadge { id: 2, hidden: true, ..Default::default() },
            ManagedBadge { id: 1, name_translations: Some([("tr".into(), "Kurucu".into())].into()), ..Default::default() },
        ];
        let visible = visible_profile_badges(&badges);
        assert_eq!(visible.iter().map(|badge| badge.id).collect::<Vec<_>>(), [3, 1]);
        assert_eq!(visible[0].icon_url.as_deref(), Some("badge.svg"));
        assert_eq!(visible[1].name_translations.as_ref().unwrap()["tr"], "Kurucu");
        badges.iter_mut().for_each(|badge| badge.hidden = true);
        assert!(visible_profile_badges(&badges).is_empty());
    }
}

#[cfg(test)]
mod banner_tests {
    use super::*;
    use crate::user_settings_profile::banner_surface;

    #[test]
    fn profile_banner_paints_black_and_presets_on_the_rounded_surface() {
        let corner = px(15.0);
        let fallback = gpui::Background::from(gpui::rgb(0xabcdef));
        let mut black = banner_surface(Some("#000000"), corner, fallback);
        assert_eq!(black.style().background, Some(gpui::Fill::from(gpui::rgb(0))));
        assert_eq!(black.style().corner_radii.top_left, Some(corner.into()));
        assert_eq!(black.style().corner_radii.top_right, Some(corner.into()));
        let mut ocean = banner_surface(Some("ocean"), corner, fallback);
        assert_ne!(ocean.style().background, Some(gpui::Fill::from(fallback)));
        for value in [None, Some(""), Some("https://cdn.jubbio.com/banner.png")] {
            let mut surface = banner_surface(value, corner, fallback);
            assert_eq!(surface.style().background, Some(gpui::Fill::from(fallback)));
        }
    }

    #[gpui::test]
    fn profile_banner_uses_current_account_unless_the_server_has_its_own(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
            let view = cx.new(|cx| HomeView::create(cx, false));
            view.update(cx, |view, cx| {
                view.bench_start("chat-history".into(), cx);
                let me = &mut view.data_mut().unwrap().me;
                me.banner_url = Some("#000000".into());
                let id = me.id;
                let guild = view.channel_sidebar_guild().unwrap();
                view.stores.profiles.users.entry(id).or_default().member_details.insert(
                    guild.clone(), serde_json::json!({"banner_url": "ocean"}),
                );
                let person = view.participant_from_any(id).unwrap();
                assert_eq!(person.banner_url.as_deref(), Some("#000000"));
                let mut preview = view.profile_preview_cover(person.banner_url.as_deref(), None, cx);
                assert_eq!(preview.style().background, Some(gpui::Fill::from(gpui::rgb(0))));
                let corner = px(crate::ui::setting_panel::PREVIEW_INNER_RADIUS);
                assert_eq!(preview.style().corner_radii.top_left, Some(corner.into()));
                assert_eq!(preview.style().corner_radii.top_right, Some(corner.into()));

                let url = "https://cdn.jubbio.com/server-banner.png";
                view.stores.users.insert(id.to_string(), serde_json::json!({"banner_url": "#000000"}));
                view.stores.profiles.users.get_mut(&id).unwrap().member_details.insert(
                    guild, serde_json::json!({"server_profile": {"banner_url": url}}),
                );
                assert_eq!(view.participant_from_any(id).unwrap().banner_url.as_deref(), Some(url));
            });
        });
    }
}
