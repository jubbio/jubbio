//! The "Sunucu bilgileri" tab as `GeneralSettings.tsx` lays it out: a two-column grid (name, description,
//! server image, banner | a sticky live preview), then the full-width splash, discovery splash,
//! visibility, member visibility and default notification sections. The logic (draft, save, pick, crop)
//! lives in `general.rs`; this file only draws.
use super::general::{url, MediaDraft};
use super::*;
use crate::ui::{
    Button, ButtonSize, ButtonVariant, Choice, ChoiceArt, ChoiceGroup, ChoiceStyle, Dialog, Input, SectionHeader, VisibilitySwitch,
    VisibilityVariant,
};
use gpui::ObjectFit;

/// The `px-3 py-3`-less outline buttons of the web's image cards (`h-8 px-3 text-xs`).
const BUTTON_TEXT: f32 = 12.0;
const MEDIA_ICONS: [&str; 4] = [
    "icons/solar-gallery-bold-duotone.svg",
    "icons/solar-upload-minimalistic-bold-duotone.svg",
    "icons/solar-letter-bold-duotone.svg",
    "icons/solar-compass-bold-duotone.svg",
];

impl HomeView {
    fn ss_gen_head(&self, icon_path: &'static str, title: &str, description: &str) -> AnyElement {
        SectionHeader::new(title).icon(icon_path).description(description).mb(8.0).element()
    }

    /// `Label` of a field: `text-sm leading-snug text-text-tertiary`.
    fn ss_gen_label(text: &str) -> AnyElement {
        div()
            .text_size(px(14.0))
            .line_height(px(19.25))
            .text_color(Theme::text_tertiary())
            .child(SharedString::from(text.to_owned()))
            .into_any_element()
    }

    /// The web's raw `<textarea>`: `min-h-[90px] rounded-md border border-border-default bg-surface-raised/40 px-3 py-2`.
    fn ss_gen_textarea(&self, input: &Entity<TextInput>, window: &Window, cx: &Context<Self>) -> AnyElement {
        let focused = input.read(cx).is_focused(window);
        let focus = input.clone();
        let mut frame = div()
            .id("ss-gen-description")
            .relative()
            .w_full()
            .min_h(px(90.0))
            .px(px(12.0))
            .py(px(8.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(if focused { alpha(Theme::accent_primary(), 0.3) } else { Theme::border_default() })
            .bg(alpha(Theme::surface_raised(), 0.4))
            .cursor_text()
            .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| focus.read(cx).focus(window));
        if !focused {
            frame = frame.hover(|style| style.border_color(Theme::border_strong()));
        } else {
            frame = frame.child(
                div()
                    .absolute()
                    .top(px(-3.0))
                    .left(px(-3.0))
                    .right(px(-3.0))
                    .bottom(px(-3.0))
                    .rounded(px(10.0))
                    .border_2()
                    .border_color(alpha(Theme::accent_primary(), 0.2)),
            );
        }
        frame.child(input.clone()).into_any_element()
    }

    /// A text field section: header, `space-y-1.5` label + field + counter.
    fn ss_gen_field_section(
        &self,
        icon_path: &'static str,
        title: &str,
        description: &str,
        label: &str,
        field: AnyElement,
        len: usize,
        max: usize,
    ) -> gpui::Div {
        div()
            .flex()
            .flex_col()
            .child(self.ss_gen_head(icon_path, title, description))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(Self::ss_gen_label(label))
                    .child(field)
                    .child(counter(len, max)),
            )
    }

    /// First letter of the server name on a picture-less tile.
    fn ss_gen_initial(name: &str) -> String {
        name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()
    }

    /// Image (cover) or the initial of the name, filling a tile.
    fn ss_gen_tile_face(
        &mut self,
        form: &GeneralForm,
        index: usize,
        key: &str,
        px_size: u32,
        initial: &str,
        initial_size: f32,
        radius: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match self.ss_general_image(form, index, px_size, px_size, cx) {
            Some(source) => gpui::img(source)
                .id(SharedString::from(key.to_owned()))
                .absolute()
                .inset_0()
                .size_full()
                .rounded(px(radius))
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            None => div()
                .text_size(px(initial_size))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(Theme::text_secondary())
                .child(SharedString::from(initial.to_owned()))
                .into_any_element(),
        }
    }

    /// `Remove`: `h-8 px-3 text-xs text-red-400 bg-red-500/10 rounded-md border border-red-500/20`.
    fn ss_gen_remove_button(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id(("ss-media-remove", index))
            .h(px(32.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.0))
            .border_1()
            .border_color(alpha(tw::red_500(), 0.2))
            .bg(alpha(tw::red_500(), 0.1))
            .text_size(px(BUTTON_TEXT))
            .line_height(px(16.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(tw::red_400())
            .cursor_pointer()
            .hover(|style| {
                style.text_color(tw::red_300()).bg(alpha(tw::red_500(), 0.15)).border_color(alpha(tw::red_500(), 0.3))
            })
            .child(crate::i18n::tr("serverSettings.general.remove"))
            .on_click(cx.listener(move |this, _, _, cx| this.ss_gen_remove_media(index, cx)))
            .into_any_element()
    }

    fn ss_gen_remove_media(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(state) = self.server_settings.as_mut().filter(|s| !s.saving) {
            state.general.media[index] =
                MediaDraft { removed: url(&state.general, index).is_some(), ..Default::default() };
        }
        cx.notify();
    }

    /// The server image section: an 80px rounded tile (camera overlay on hover) and its buttons.
    fn ss_gen_image_section(&mut self, form: &GeneralForm, initial: &str, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let has_image = !form.media[0].removed && (form.media[0].upload.is_some() || url(form, 0).is_some());
        let face = self.ss_gen_tile_face(form, 0, "ss-media-0", 80, initial, 18.0, 16.0, cx);
        let tile = div()
            .id("ss-gen-avatar")
            .group("ss-gen-avatar")
            .relative()
            .size(px(80.0))
            .flex_none()
            .rounded(px(16.0))
            .overflow_hidden()
            .bg(alpha(Theme::surface_overlay(), 0.6))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| this.ss_general_begin_media(0, cx)))
            .child(face)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(4.0))
                    .bg(alpha(tw::black(), 0.5))
                    .opacity(0.0)
                    .group_hover("ss-gen-avatar", |style| style.opacity(1.0))
                    .child(icon("icons/solar-camera-bold-duotone.svg", 20.0, tw::white()))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .line_height(px(15.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(alpha(tw::white(), 0.8))
                            .child(tr("serverSettings.general.change")),
                    ),
            );
        let actions = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                Button::new(("ss-media-change", 0usize), tr("serverSettings.general.changeIcon"))
                    .variant(ButtonVariant::Outline)
                    .size(ButtonSize::Sm)
                    .into_div()
                    .text_size(px(BUTTON_TEXT))
                    .on_click(cx.listener(|this, _, _, cx| this.ss_general_begin_media(0, cx))),
            )
            .when(has_image, |column| column.child(self.ss_gen_remove_button(0, cx)));
        div()
            .relative()
            .flex()
            .flex_col()
            .child(crate::ui::setting_panel::section_anchor("general-visuals"))
            .child(self.ss_gen_head(
                MEDIA_ICONS[0],
                tr("serverSettings.general.serverImage"),
                tr("serverSettings.general.serverImageDesc"),
            ))
            .child(div().flex().items_center().gap(px(16.0)).child(tile).child(actions))
            .into_any_element()
    }

    /// One dashed upload card (`h-40 rounded-2xl border border-dashed`): the picture or the upload hint, with the
    /// change / remove buttons at the top right.
    fn ss_gen_dropzone(
        &mut self,
        form: &GeneralForm,
        index: usize,
        hint_key: &'static str,
        change_key: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tr = crate::i18n::tr;
        let group = SharedString::from(format!("ss-drop-{index}"));
        let source = self.ss_general_image(form, index, 760, 320, cx);
        let preview = source.is_some();
        let removable = !form.media[index].removed && (form.media[index].upload.is_some() || url(form, index).is_some());
        let mut card = div()
            .id(("ss-gen-drop", index))
            .group(group.clone())
            .relative()
            .min_h(px(160.0))
            .flex_1()
            .rounded(px(16.0))
            .border_1()
            // an uploaded image gets the plain (raised) frame; the dashed one is the empty drop zone
            .when(!preview, |card| card.border_dashed())
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_raised(), 0.4))
            .overflow_hidden();
        card = match source {
            Some(source) => card.child(
                gpui::img(source)
                    .id(SharedString::from(format!("ss-media-{index}")))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(16.0))
                    .object_fit(ObjectFit::Cover),
            ),
            None => card.child(
                div()
                    .id(("ss-gen-drop-hint", index))
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.3)))
                    .on_click(cx.listener(move |this, _, _, cx| this.ss_general_begin_media(index, cx)))
                    .child(icon(MEDIA_ICONS[if index == 1 { 1 } else { index }], 32.0, Theme::text_muted()))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .text_color(Theme::text_muted())
                            .group_hover(group.clone(), |style| style.text_color(Theme::text_tertiary()))
                            .child(tr(hint_key)),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .line_height(px(16.5))
                            .text_color(Theme::text_muted())
                            .child(tr("serverSettings.general.bannerRecommended")),
                    ),
            ),
        };
        // `Button` of the web at `text-xs`; `Button::frame` carries no hover of its own, so each one registers its single hover here
        let change = Button::frame(("ss-media-change", index))
            .h(px(if preview { 28.0 } else { 32.0 }))
            .px(px(if preview { 10.0 } else { 12.0 }))
            .flex_none()
            .rounded(px(8.0))
            .border_1()
            .text_size(px(BUTTON_TEXT))
            .line_height(px(16.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .whitespace_nowrap()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.ss_general_begin_media(index, cx)))
            .child(tr(change_key));
        let change = if preview {
            change
                .bg(alpha(tw::white(), 0.2))
                .border_color(alpha(tw::white(), 0.2))
                .text_color(tw::white())
                .hover(|style| style.bg(alpha(tw::white(), 0.3)).border_color(alpha(tw::white(), 0.3)))
        } else {
            change
                .bg(alpha(Theme::surface_overlay(), 0.8))
                .border_color(Theme::border_default())
                .text_color(Theme::text_primary())
                .hover(|style| style.bg(Theme::surface_overlay()))
        };
        let remove = removable.then(|| {
            Button::frame(("ss-media-remove", index))
                .h(px(28.0))
                .px(px(8.0))
                .flex_none()
                .rounded(px(8.0))
                .text_size(px(BUTTON_TEXT))
                .line_height(px(16.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(alpha(tw::white(), 0.8))
                .whitespace_nowrap()
                .cursor_pointer()
                .hover(|style| style.bg(alpha(tw::white(), 0.15)).text_color(tw::white()))
                .on_click(cx.listener(move |this, _, _, cx| this.ss_gen_remove_media(index, cx)))
                .child(tr("serverSettings.general.remove"))
        });
        card.child(
            div()
                .absolute()
                .top(px(8.0))
                .right(px(8.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .when(preview, |bar| bar.p(px(6.0)).rounded(px(8.0)).bg(alpha(tw::black(), 0.6)))
                .child(change)
                .children(remove),
        )
        .into_any_element()
    }

    fn ss_gen_banner_section(&mut self, form: &GeneralForm, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        div()
            .flex()
            .flex_col()
            .child(self.ss_gen_head(
                MEDIA_ICONS[1],
                tr("serverSettings.general.banner"),
                tr("serverSettings.general.bannerDesc"),
            ))
            .child(self.ss_gen_dropzone(form, 1, "serverSettings.general.bannerUploadHint", "serverSettings.general.changeBanner", cx))
            .into_any_element()
    }

    fn ss_gen_discovery_section(&mut self, form: &GeneralForm, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        div()
            .flex()
            .flex_col()
            .child(self.ss_gen_head(
                MEDIA_ICONS[3],
                tr("serverSettings.general.discoverySplash"),
                tr("serverSettings.general.discoverySplashDesc"),
            ))
            .child(self.ss_gen_dropzone(
                form,
                3,
                "serverSettings.general.discoverySplashUploadHint",
                "serverSettings.general.changeDiscoverySplash",
                cx,
            ))
            .into_any_element()
    }

    /// The live preview card beside the first sections (`aside`): banner, icon, name, description, counts and the footer.
    fn ss_gen_aside_card(
        &mut self,
        form: &GeneralForm,
        name: &str,
        description: &str,
        counts: Option<(i64, i64)>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tr = crate::i18n::tr;
        let initial = Self::ss_gen_initial(name);
        let mut cover = div()
            .relative()
            .w_full()
            .h(px(128.0))
            .flex_none()
            .rounded_t(px(15.0))
            .bg(gpui::linear_gradient(
                135.0,
                gpui::linear_color_stop(alpha(Theme::accent_primary(), 0.2), 0.0),
                gpui::linear_color_stop(alpha(Theme::accent_primary(), 0.0), 1.0),
            ));
        if let Some(source) = self.ss_general_image(form, 1, 560, 256, cx) {
            cover = cover.child(
                gpui::img(source)
                    .id("ss-live-banner")
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded_t(px(15.0))
                    .object_fit(ObjectFit::Cover),
            );
        }
        let icon_tile = div()
            .relative()
            .size(px(64.0))
            .flex_none()
            .rounded(px(16.0))
            .overflow_hidden()
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_overlay())
            .flex()
            .items_center()
            .justify_center()
            .child(self.ss_gen_tile_face(form, 0, "ss-live-icon", 64, &initial, 20.0, 15.0, cx));
        // ring-4 ring-surface-raised
        let ringed = div().rounded(px(20.0)).p(px(4.0)).bg(Theme::surface_raised()).child(icon_tile);
        let stats = match counts {
            Some((members, online)) => div()
                .mt(px(8.0))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(11.0))
                .line_height(px(16.5))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .child(
                    div().text_color(Theme::accent_primary_text()).child(SharedString::from(format!(
                        "{} {}",
                        online.max(0),
                        tr("serverSettings.general.online")
                    ))),
                )
                .child(div().mx(px(6.0)).size(px(6.0)).rounded_full().bg(Theme::surface_inset()))
                .child(
                    div()
                        .text_color(Theme::text_tertiary())
                        .child(SharedString::from(format!("{members} {}", tr("serverSettings.general.member")))),
                ),
            None => div()
                .mt(px(8.0))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .child(div().h(px(10.0)).w(px(64.0)).rounded(px(4.0)).bg(alpha(Theme::surface_inset(), 0.6)))
                .child(div().h(px(10.0)).w(px(40.0)).rounded(px(4.0)).bg(alpha(Theme::surface_inset(), 0.6))),
        };
        let body = div()
            .px(px(16.0))
            .pb(px(16.0))
            .mt(px(-40.0))
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .gap(px(8.0))
            .child(ringed)
            .child(
                div()
                    .w_full()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(16.0))
                            .line_height(px(24.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(name.to_owned())),
                    )
                    .when(!description.is_empty(), |column| {
                        column.child(
                            div()
                                .mt(px(2.0))
                                .max_h(px(48.0))
                                .overflow_hidden()
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .text_color(Theme::text_tertiary())
                                .child(SharedString::from(description.to_owned())),
                        )
                    })
                    .child(stats),
            );
        div()
            .w_full()
            .rounded(px(16.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_raised(), 0.4))
            .overflow_hidden()
            .shadow_lg()
            .flex()
            .flex_col()
            .child(cover)
            .child(body)
            .into_any_element()
    }

    /// The invite-card mockup beside the splash upload (`InviteModal` proportions).
    fn ss_gen_splash_mockup(
        &mut self,
        form: &GeneralForm,
        name: &str,
        description: &str,
        counts: Option<(i64, i64)>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tr = crate::i18n::tr;
        let initial = Self::ss_gen_initial(name);
        let splash = self.ss_general_image(form, 2, 640, 360, cx);
        let has_splash = splash.is_some();
        let mut backdrop = div().absolute().inset_0().rounded(px(16.0)).overflow_hidden().bg(gpui::linear_gradient(
            135.0,
            gpui::linear_color_stop(Theme::surface_overlay(), 0.0),
            gpui::linear_color_stop(Theme::surface_base(), 1.0),
        ));
        if let Some(source) = splash {
            backdrop = backdrop
                .child(
                    gpui::img(source)
                        .id("ss-splash-bg")
                        .absolute()
                        .inset_0()
                        .size_full()
                        .rounded(px(16.0))
                        .object_fit(ObjectFit::Cover),
                )
                .child(div().absolute().inset_0().rounded(px(16.0)).bg(alpha(tw::black(), 0.5)));
        }
        let mut mini_banner = div().relative().w_full().h(px(56.0)).overflow_hidden().rounded_t(px(11.0)).bg(
            gpui::linear_gradient(
                135.0,
                gpui::linear_color_stop(alpha(Theme::surface_overlay(), 0.5), 0.0),
                gpui::linear_color_stop(alpha(Theme::surface_raised(), 0.5), 1.0),
            ),
        );
        if let Some(source) = self.ss_general_image(form, 1, 340, 112, cx) {
            mini_banner = mini_banner
                .child(
                    gpui::img(source)
                        .id("ss-splash-banner")
                        .absolute()
                        .inset_0()
                        .size_full()
                        .rounded_t(px(11.0))
                        .object_fit(ObjectFit::Cover),
                )
                .child(div().absolute().inset_0().bg(gpui::linear_gradient(
                    180.0,
                    gpui::linear_color_stop(alpha(Theme::surface_base(), 0.0), 0.0),
                    gpui::linear_color_stop(alpha(Theme::surface_base(), 0.8), 1.0),
                )));
        }
        let avatar = div()
            .relative()
            .size(px(40.0))
            .rounded_full()
            .border_2()
            .border_color(Theme::surface_raised())
            .bg(Theme::surface_overlay())
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .shadow_lg()
            .child(self.ss_gen_tile_face(form, 0, "ss-splash-icon", 40, &initial, 12.0, 20.0, cx));
        let online = counts.map(|(_, online)| online.max(0)).unwrap_or(0);
        let counts_row = div()
            .mt(px(6.0))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(div().size(px(6.0)).rounded_full().bg(tw::emerald_400()))
                    .child(
                        div()
                            .text_size(px(9.0))
                            .line_height(px(13.5))
                            .text_color(Theme::text_tertiary())
                            .child(SharedString::from(format!("{online} {}", tr("serverSettings.general.online")))),
                    ),
            )
            .children(counts.map(|(members, _)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(div().size(px(6.0)).rounded_full().bg(Theme::surface_inset()))
                    .child(
                        div()
                            .text_size(px(9.0))
                            .line_height(px(13.5))
                            .text_color(Theme::text_tertiary())
                            .child(SharedString::from(format!("{members} {}", tr("serverSettings.general.member")))),
                    )
            }));
        let content = div()
            .px(px(12.0))
            .pt(px(6.0))
            .pb(px(12.0))
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .child(
                div()
                    .w_full()
                    .truncate()
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .child(SharedString::from(name.to_owned())),
            )
            .when(!description.is_empty(), |column| {
                column.child(
                    div()
                        .w_full()
                        .mt(px(2.0))
                        .h(px(13.5))
                        .overflow_hidden()
                        .text_size(px(9.0))
                        .line_height(px(13.5))
                        .text_color(Theme::text_tertiary())
                        .child(SharedString::from(description.to_owned())),
                )
            })
            .child(counts_row)
            .child(
                div()
                    .mt(px(10.0))
                    .w_full()
                    .h(px(24.0))
                    .rounded(px(8.0))
                    .bg(alpha(Theme::accent_primary(), 0.8))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(10.0))
                    .line_height(px(15.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(tw::black())
                    .child(tr("serverSettings.general.splashPreviewJoinButton")),
            );
        let server_card = div()
            .w_full()
            .max_w(px(170.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(alpha(Theme::border_strong(), 0.3))
            .bg(alpha(Theme::surface_raised(), 0.9))
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(mini_banner)
            .child(div().flex().justify_center().mt(px(-20.0)).child(avatar))
            .child(content);
        let _ = has_splash;
        div()
            .w_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .relative()
                    .w_full()
                    .rounded(px(16.0))
                    .border_1()
                    .border_color(Theme::border_default())
                    .overflow_hidden()
                    .shadow_lg()
                    .child(backdrop)
                    .child(div().relative().flex().flex_col().items_center().px(px(20.0)).py(px(28.0)).child(server_card)),
            )
            .child(
                div()
                    .mt(px(6.0))
                    .text_center()
                    .text_size(px(10.0))
                    .line_height(px(15.0))
                    .text_color(Theme::text_muted())
                    .child(tr("serverSettings.general.splashPreviewLabel")),
            )
            .into_any_element()
    }

    fn ss_gen_splash_section(
        &mut self,
        form: &GeneralForm,
        name: &str,
        description: &str,
        counts: Option<(i64, i64)>,
        wide: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tr = crate::i18n::tr;
        let upload = self.ss_gen_dropzone(form, 2, "serverSettings.general.splashUploadHint", "serverSettings.general.changeSplash", cx);
        let mockup = wide.then(|| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .justify_center()
                .child(self.ss_gen_splash_mockup(form, name, description, counts, cx))
        });
        div()
            .flex()
            .flex_col()
            .child(self.ss_gen_head(
                MEDIA_ICONS[2],
                tr("serverSettings.general.splash"),
                tr("serverSettings.general.splashDesc"),
            ))
            .child(
                div()
                    .w_full()
                    .flex()
                    .gap(px(16.0))
                    .child({
                        // the upload card takes two parts of the row, the preview one
                        // beside the preview the card is as tall as its box (the caption under it is 6 + 15px)
                        let mut column = div().flex_1().min_w_0().flex().flex_col().pb(px(if wide { 21.0 } else { 0.0 })).child(upload);
                        column.style().flex_grow = Some(2.0);
                        column
                    })
                    .children(mockup),
            )
            .into_any_element()
    }

    /// `Sunucu Görünürlüğü`, `Üye Görünürlüğü` and the default notification level.
    fn ss_gen_visibility_sections(&mut self, form: &GeneralForm, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let tr = crate::i18n::tr;
        let visibility = div()
            .relative()
            .flex()
            .flex_col()
            .child(crate::ui::setting_panel::section_anchor("general-visibility"))
            .child(self.ss_gen_head(
                "icons/solar-eye-bold-duotone.svg",
                tr("serverSettings.general.visibility"),
                tr("serverSettings.general.visibilityDesc"),
            ))
            .child(
                VisibilitySwitch::new(
                    "ss-public",
                    form.is_public,
                    tr("serverSettings.general.visibilityLabel"),
                    tr("serverSettings.general.visibilityPublic"),
                    tr("serverSettings.general.visibilityPrivate"),
                )
                .on_change(cx.listener(|this, value: &bool, _, cx| {
                    if let Some(s) = this.server_settings.as_mut().filter(|s| !s.saving) {
                        s.general.is_public = *value;
                        s.general.is_discoverable = *value && s.general.base_is_discoverable;
                    }
                    cx.notify();
                })),
            )
            .into_any_element();
        let members = div()
            .flex()
            .flex_col()
            .child(self.ss_gen_head(
                "icons/solar-users-group-rounded-bold-duotone.svg",
                tr("serverSettings.general.memberVisibility"),
                tr("serverSettings.general.memberVisibilityDesc"),
            ))
            .child(
                VisibilitySwitch::new(
                    "ss-hide-offline",
                    form.hide_offline,
                    tr("serverSettings.general.hideInactive"),
                    tr("serverSettings.general.hideInactiveOn"),
                    tr("serverSettings.general.hideInactiveOff"),
                )
                .variant(VisibilityVariant::HideOffline)
                .on_change(cx.listener(|this, value: &bool, _, cx| {
                    if let Some(s) = this.server_settings.as_mut().filter(|s| !s.saving) {
                        s.general.hide_offline = *value;
                    }
                    cx.notify();
                })),
            )
            .into_any_element();
        // the kit's tile choice (the settings pages' picker) with an icon on each option, instead of the web's plain boxes
        let view = cx.entity();
        let notification = div()
            .flex()
            .flex_col()
            .child(self.ss_gen_head(
                "icons/solar-letter-bold-duotone.svg",
                tr("serverSettings.general.defaultNotificationLevel"),
                tr("serverSettings.general.defaultNotificationLevelDesc"),
            ))
            .child(
                ChoiceGroup::new(
                    "ss-default-notification",
                    vec![
                        Choice::new("0", tr("serverSettings.general.notifAllMessages"), ChoiceArt::Icon("icons/solar-chat-round-dots-bold-duotone.svg"))
                            .desc(tr("serverSettings.general.notifAllMessagesDesc")),
                        Choice::new("1", tr("serverSettings.general.notifOnlyMentions"), ChoiceArt::Icon(crate::ui::action_icons::MENTION))
                            .desc(tr("serverSettings.general.notifOnlyMentionsDesc")),
                    ],
                    form.notification_level.to_string(),
                )
                .columns(2)
                .style(ChoiceStyle::Tiles)
                .on_select(move |value, _, cx| {
                    let level = value.parse::<i64>().unwrap_or(0);
                    view.update(cx, |this, cx| {
                        if let Some(s) = this.server_settings.as_mut().filter(|s| !s.saving) {
                            s.general.notification_level = level;
                        }
                        cx.notify();
                    });
                }),
            )
            .into_any_element();
        vec![visibility, members, notification]
    }

    pub(super) fn ss_general_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let state = self.server_settings.as_ref().expect("open");
        if !state.general.loaded {
            if let Some(error) = &state.general.error {
                return div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(Theme::text_secondary())
                            .child(SharedString::from(error.clone())),
                    )
                    .child(
                        Button::new("ss-general-retry", tr("common.retry")).on_click(cx.listener(|this, _, _, cx| {
                            if let Some(guild) = this.server_settings.as_ref().map(|s| s.guild_id.clone()) {
                                this.load_server_settings_general(guild, cx);
                            }
                        })),
                    )
                    .into_any_element();
            }
            return div()
                .py(px(48.0))
                .child(crate::ui::spinner("ss-gen-load", 28.0, Theme::text_muted()))
                .into_any_element();
        }
        let (form, name, desc) = (state.general.clone(), state.name.clone(), state.desc.clone());
        let (row, eased_top, scroll, counts) =
            (state.general_row.clone(), state.general_aside_top.clone(), state.content_scroll.clone(), state.general_members);
        let columns = self.settings_profile_columns();
        let dirty = self.ss_any_dirty(cx);
        let name_text = name.read(cx).text().to_owned();
        let desc_text = desc.read(cx).text().to_owned();
        let shown_name = {
            let trimmed = name_text.trim();
            if trimmed.is_empty() { tr("serverSettings.serverFallback").to_owned() } else { trimmed.to_owned() }
        };
        let shown_desc = desc_text.trim().to_owned();
        let initial = Self::ss_gen_initial(&shown_name);

        let name_field = {
            let focused = name.read(cx).is_focused(window);
            let focus = name.clone();
            Input::new("ss-gen-name")
                .focused(focused)
                .on_press(move |_, window, cx| focus.read(cx).focus(window))
                .child(name.clone())
                .into_any_element()
        };
        let name_section = self
            .ss_gen_field_section(
                "icons/solar-text-bold-duotone.svg",
                tr("serverSettings.general.serverName"),
                &crate::i18n::format("serverSettings.general.serverNameDesc", &[("max", "64")]),
                tr("serverSettings.general.nameLabel"),
                name_field,
                name_text.chars().count(),
                NAME_MAX,
            )
            .id("general-basic")
            .relative()
            .child(crate::ui::setting_panel::section_anchor("general-basic"));
        let desc_field = self.ss_gen_textarea(&desc, window, cx);
        let desc_section = self.ss_gen_field_section(
            "icons/solar-file-text-bold-duotone.svg",
            tr("serverSettings.general.description"),
            &crate::i18n::format("serverSettings.general.descriptionDesc", &[("max", "190")]),
            tr("serverSettings.general.descriptionLabel"),
            desc_field,
            desc_text.chars().count(),
            DESC_MAX,
        );
        let image_section = self.ss_gen_image_section(&form, &initial, cx);
        let banner_section = self.ss_gen_banner_section(&form, cx);

        // `space-y-8` column of the first four sections
        let main = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(32.0))
            .child(name_section)
            .child(separator())
            .child(desc_section)
            .child(separator())
            .child(image_section)
            .child(separator())
            .child(banner_section);

        // `grid lg:grid-cols-[minmax(0,1fr)_280px] gap-4`: the sticky preview only lives beside these sections
        let first = if columns {
            let card = self.ss_gen_aside_card(&form, &shown_name, &shown_desc, counts, cx);
            div()
                .relative()
                .w_full()
                .flex()
                .items_start()
                .gap(px(16.0))
                .child(main)
                .child(
                    {
                        let mut aside = div().w(px(280.0)).flex_none();
                        aside.style().align_self = Some(gpui::AlignSelf::Stretch);
                        aside.child(crate::ui::sticky::StickyColumn::new(
                            card,
                            scroll,
                            if dirty { 92.0 } else { 24.0 },
                            row.clone(),
                            eased_top,
                        ))
                    },
                )
                .child(crate::ui::sticky::row_probe(row))
                .into_any_element()
        } else {
            main.into_any_element()
        };

        // `space-y-8 mt-8` sections below the grid
        let splash = self.ss_gen_splash_section(&form, &shown_name, &shown_desc, counts, columns, cx);
        let discovery = self.ss_gen_discovery_section(&form, cx);
        let mut rest = div()
            .w_full()
            .mt(px(32.0))
            .flex()
            .flex_col()
            .gap(px(32.0))
            .child(separator())
            .child(splash)
            .child(separator())
            .child(discovery);
        if let Some(permissions) = self.owner_settings_section(cx) {
            rest = rest.child(separator()).child(permissions);
        }
        for section in self.ss_gen_visibility_sections(&form, cx) {
            rest = rest.child(separator()).child(section);
        }
        div().w_full().flex_none().flex().flex_col().child(first).child(rest).into_any_element()
    }

    /// Shared upload dialog for the server icon, banner and role icons.
    pub(super) fn ss_general_type_picker(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.server_settings.as_ref()?;
        let target = state.upload_picker?;
        let role = target == UploadTarget::RoleIcon;
        let banner = target == UploadTarget::General(1);
        let required = if banner { 3 } else { 1 };
        let tier = self
            .stores
            .guild_fuel
            .get(&state.guild_id)
            .and_then(|row| crate::wire::uint(&row["boost_tier"]))
            .unwrap_or(0);
        let has_tier = tier >= required;
        let guild = state.guild_id.clone();
        let close = cx.entity();
        let tr = crate::i18n::tr;
        let chip = |text: &str| {
            div()
                .px(px(6.0))
                .py(px(2.0))
                .rounded(px(6.0))
                .bg(alpha(Theme::surface_overlay(), 0.6))
                .border_1()
                .border_color(alpha(Theme::border_default(), 0.5))
                .text_size(px(9.0))
                .line_height(px(13.5))
                .font_family("Consolas")
                .font_weight(FontWeight::MEDIUM)
                .text_color(Theme::text_muted())
                .child(SharedString::from(text.to_owned()))
        };
        let titles = |title: &str, description: &str| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .child(
                    div()
                        .text_size(px(13.0))
                        .line_height(px(19.5))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(Theme::text_primary())
                        .child(SharedString::from(title.to_owned())),
                )
                .child(
                    div()
                        .mt(px(2.0))
                        .text_center()
                        .text_size(px(11.0))
                        .line_height(px(17.875))
                        .text_color(Theme::text_muted())
                        .child(SharedString::from(description.to_owned())),
                )
        };
        let card_base = |id: &'static str| {
            div()
                .id(id)
                .group(id)
                .relative()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.0))
                .p(px(16.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(alpha(Theme::border_default(), 0.8))
                .overflow_hidden()
        };
        let normal_desc = tr(if role { "roles.iconStatic" } else { "serverSettings.general.normalImageDesc" });
        let animated_desc = if role {
            crate::server_settings_roles::role_gif_description(has_tier)
        } else {
            tr("serverSettings.general.animatedImageDesc").to_owned()
        };
        let limits = if role {
            crate::server_settings_roles::role_icon_limits()
        } else {
            tr("serverSettings.general.maxFileSize").to_owned()
        };
        let normal = card_base("ss-upload-normal")
            .bg(alpha(Theme::surface_inset(), 0.3))
            .cursor_pointer()
            .hover(|style| style.bg(alpha(Theme::surface_inset(), 0.5)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.ss_pick_upload(target, false, cx);
            }))
            .child(icon("icons/lucide-image-plus.svg", 32.0, Theme::text_tertiary()))
            .child(titles(tr("serverSettings.general.normalImage"), normal_desc))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .mt_auto()
                    .items_center()
                    .justify_center()
                    .gap(px(4.0))
                    .when(!role, |row| row.child(chip(".jpg")))
                    .child(chip(".png"))
                    .child(chip(".webp")),
            );
        let mut animated = card_base("ss-upload-animated")
            .bg(alpha(Theme::surface_inset(), if has_tier { 0.3 } else { 0.2 }))
            .child(icon(
                "icons/solar-play-circle-bold-duotone.svg",
                32.0,
                if has_tier { Theme::text_tertiary() } else { Theme::text_muted() },
            ))
            .child(titles(tr("serverSettings.general.animatedImage"), &animated_desc))
            .child(div().mt_auto().flex().items_center().justify_center().child(chip(".gif")));
        if has_tier {
            animated = animated
                .cursor_pointer()
                .hover(|style| style.bg(alpha(Theme::surface_inset(), 0.5)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.ss_pick_upload(target, true, cx);
                }));
        } else {
            animated = animated
                .child(
                    div()
                        .absolute()
                        .top(px(8.0))
                        .right(px(8.0))
                        .size(px(20.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(alpha(Theme::surface_overlay(), 0.9))
                        .border_1()
                        .border_color(alpha(Theme::border_default(), 0.6))
                        .child(icon("icons/solar-lock-bold.svg", 10.0, Theme::text_muted())),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(12.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(alpha(Theme::surface_base(), 0.8))
                        .opacity(0.0)
                        .group_hover("ss-upload-animated", |style| style.opacity(1.0))
                        .child(
                            div()
                                .id("ss-upload-unlock")
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .px(px(12.0))
                                .py(px(6.0))
                                .rounded_full()
                                .bg(Theme::accent_primary())
                                .text_size(px(11.0))
                                .line_height(px(16.5))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_on_accent())
                                .cursor_pointer()
                                .hover(|style| style.opacity(0.9))
                                .child(icon("icons/solar-gas-station-bold.svg", 12.0, Theme::text_on_accent()))
                                .child(SharedString::from(crate::i18n::format(
                                    "serverSettings.general.unlockWithTier",
                                    &[("tier", &required.to_string())],
                                )))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.close_server_settings(cx);
                                    this.open_guild_fuel(guild.clone(), cx);
                                })),
                        ),
                );
        }
        Some(
            Dialog::new("ss-upload-type")
                .plain()
                .max_width(448.0)
                .on_dismiss(move |_, cx| {
                    close.update(cx, |this, cx| {
                        if let Some(s) = this.server_settings.as_mut() {
                            s.upload_picker = None;
                        }
                        cx.notify();
                    })
                })
                .child(
                    crate::ui::dialog::dialog_header()
                        .px(px(20.0))
                        .pt(px(20.0))
                        .pb(px(16.0))
                        .gap(px(6.0))
                        .child(crate::ui::dialog::dialog_title(
                            tr(if !banner {
                                "serverSettings.general.chooseIconType"
                            } else {
                                "serverSettings.general.chooseBannerType"
                            }),
                            18.0,
                        ))
                        .child(crate::ui::dialog::dialog_description(tr("serverSettings.general.chooseTypeDesc"), 14.0)),
                )
                .child(div().px(px(20.0)).pb(px(20.0)).flex().gap(px(12.0)).child(normal).child(animated))
                .child(
                    div()
                        .px(px(20.0))
                        .py(px(12.0))
                        .border_t_1()
                        .border_color(Theme::border_subtle())
                        .bg(alpha(Theme::surface_base(), 0.5))
                        .text_center()
                        .text_size(px(11.0))
                        .line_height(px(16.5))
                        .text_color(Theme::text_muted())
                        .child(SharedString::from(limits)),
                )
                .into_any_element(),
        )
    }
}
