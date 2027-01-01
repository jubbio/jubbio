//! Account information and decorations share a single draft and a sticky preview.
use crate::home::HomeView;
use crate::user_settings::Tab;
use crate::theme::{alpha, tw, Theme};
use crate::ui::icon;
use gpui::{
    Window,
    div, img, prelude::*, px, AnyElement, Context, ElementId, FontWeight, Rgba, SharedString,
};

/// `BANNER_PRESETS` of `utils/bannerPresets.ts`: id, label and the fill (one colour, or a 135deg
/// gradient through the listed stops).
pub(crate) const BANNER_PRESETS: &[(&str, &str, &[u32])] = &[
    ("slate", "Slate", &[0x334155]),
    ("rose", "Rose", &[0xe11d48]),
    ("orange", "Orange", &[0xea580c]),
    ("amber", "Amber", &[0xd97706]),
    ("emerald", "Emerald", &[0x059669]),
    ("cyan", "Cyan", &[0x0891b2]),
    ("blue", "Blue", &[0x2563eb]),
    ("violet", "Violet", &[0x7c3aed]),
    ("pink", "Pink", &[0xdb2777]),
    ("sunset", "Sunset", &[0xf093fb, 0xf5576c]),
    ("ocean", "Ocean", &[0x667eea, 0x764ba2]),
    ("forest", "Forest", &[0x11998e, 0x38ef7d]),
    ("night", "Night", &[0x0f0c29, 0x302b63, 0x24243e]),
    ("fire", "Fire", &[0xf12711, 0xf5af19]),
    ("mint", "Mint", &[0x43e97b, 0x38f9d7]),
    ("lavender", "Lavender", &[0xa18cd1, 0xfbc2eb]),
    ("arctic", "Arctic", &[0xe0eafc, 0xcfdef3]),
    ("ember", "Ember", &[0xff4e50, 0xf9d423]),
    ("gold", "Gold", &[0xf7971e, 0xffd200]),
];

pub(crate) const PREVIEW_WIDTH: f32 = 280.;
const DISPLAY_NAME_MAX: usize = 50;
const PRONOUNS_MAX: usize = 40;

pub(crate) fn pronouns_input(text: &str, cx: &mut Context<HomeView>) -> gpui::Entity<crate::input::TextInput> {
    let input = cx.new(|cx| {
        let mut input = crate::input::TextInput::new(crate::i18n::tr("profile.pronounsPlaceholder"), false, cx)
            .with_max_len(PRONOUNS_MAX)
            .with_char_filter(|c| !c.is_control() && !matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'));
        input.set_text(text, cx);
        input
    });
    cx.subscribe(&input, |_, _, _: &crate::input::Edited, cx| cx.notify()).detach();
    input
}

pub(crate) fn pronouns_field(input: &gpui::Entity<crate::input::TextInput>, server: bool, cx: &mut Context<HomeView>) -> gpui::Div {
    let (id, label, hint) = if server {
        ("server-profile-pronouns", "profile.serverPronouns", "profile.serverPronounsHint")
    } else {
        ("profile-pronouns", "profile.pronouns", "profile.pronounsHint")
    };
    div().w_full().min_w_0().flex().flex_col().gap(px(6.0))
        .child(crate::ui::Field::new(id, input).label(t(label)).label_color(Theme::text_tertiary()).box_height(48.0))
        .child(div().flex().justify_between().gap(px(8.0))
            .child(div().flex_1().min_w_0().text_size(px(12.0)).line_height(px(16.0)).text_color(Theme::text_muted()).child(t(hint)))
            .child(counter(input.read(cx).text().chars().count(), PRONOUNS_MAX)))
}

const BIO_MAX: usize = 500;

/// `resolveBannerColor`: a hex colour or a preset slug as paint stops (`None` for URLs / empty).
pub(crate) fn banner_fill(value: &str) -> Option<Vec<Rgba>> {
    if value.is_empty() || value.starts_with("http") {
        return None;
    }
    if let Some(hex) = value.strip_prefix('#') {
        return u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 6).map(|c| vec![gpui::rgb(c)]);
    }
    BANNER_PRESETS
        .iter()
        .find(|(id, _, _)| *id == value)
        .map(|(_, _, stops)| stops.iter().map(|c| gpui::rgb(*c)).collect())
}

// GPUI clips overflow to a rectangle. Round the layer that actually paints each corner.
fn fill_box(stops: &[Rgba], corner: gpui::Pixels) -> gpui::Div {
    use gpui::{linear_color_stop, linear_gradient};
    let gradient = |a: Rgba, b: Rgba| linear_gradient(135.0, linear_color_stop(a, 0.0), linear_color_stop(b, 1.0));
    let surface = div().rounded_t(corner);
    match stops {
        [] => surface,
        [one] => surface.bg(*one),
        [from, mid, to] => surface.child(
            div().absolute().inset_0().size_full().flex()
                .child(div().flex_1().h_full().rounded_tl(corner).bg(gradient(*from, *mid)))
                .child(div().flex_1().h_full().rounded_tr(corner).bg(gradient(*mid, *to))),
        ),
        [from, .., to] => surface.bg(gradient(*from, *to)),
    }
}

pub(crate) fn banner_surface(value: Option<&str>, corner: gpui::Pixels, fallback: gpui::Background) -> gpui::Div {
    match value.and_then(banner_fill) {
        Some(stops) => fill_box(&stops, corner),
        None => div().rounded_t(corner).bg(fallback),
    }
}

/// A round swatch of a banner fill. The overflow mask is a rectangle, so the corners come from the
/// quads themselves: a three-stop preset is a full circle plus a second full circle clipped to the right
/// half by a rectangle (a straight edge), never two half boxes.
fn swatch(stops: &[Rgba], side: f32) -> gpui::Div {
    use gpui::{linear_color_stop, linear_gradient};
    let gradient = |from: Rgba, to: Rgba| linear_gradient(135.0, linear_color_stop(from, 0.0), linear_color_stop(to, 1.0));
    match stops {
        [] => div().size_full().rounded_full(),
        [one] => div().size_full().rounded_full().bg(*one),
        [from, to] => div().size_full().rounded_full().bg(gradient(*from, *to)),
        [from, mid, to] => div().relative().size_full()
            .child(div().absolute().inset_0().rounded_full().bg(gradient(*from, *mid)))
            .child(
                div().absolute().top_0().right_0().w(px(side / 2.0)).h(px(side)).overflow_hidden().child(
                    div().absolute().top_0().left(px(-side / 2.0)).w(px(side)).h(px(side)).rounded_full().bg(gradient(*mid, *to)),
                ),
            ),
        [from, .., to] => div().size_full().rounded_full().bg(gradient(*from, *to)),
    }
}

/// `<Separator className="bg-surface-overlay/70" />`
/// Render the hue selector once at 2x so it stays round on high-DPI screens.
fn custom_color_swatch() -> gpui::Div {
    static WHEEL: std::sync::LazyLock<std::sync::Arc<gpui::RenderImage>> = std::sync::LazyLock::new(|| {
        let pixels = image::RgbaImage::from_fn(48, 48, |x, y| {
            let hue = (x as f32 - 23.5).atan2(23.5 - y as f32) / std::f32::consts::TAU;
            let c = gpui::hsla(hue.rem_euclid(1.), 1., 0.5, 1.).to_rgb();
            image::Rgba([(c.b * 255.) as u8, (c.g * 255.) as u8, (c.r * 255.) as u8, 255])
        });
        std::sync::Arc::new(gpui::RenderImage::new([image::Frame::new(pixels)]))
    });
    div().size_full().child(img(WHEEL.clone()).size_full().rounded_full())
}

fn separator() -> AnyElement {
    crate::ui::Separator::horizontal().color(alpha(Theme::surface_overlay(), 0.7)).into_any_element()
}

fn t(key: &'static str) -> SharedString {
    SharedString::from(crate::i18n::tr(key).to_owned())
}

/// shadcn `Button variant="outline"` at `h-8 px-3 text-xs`.
fn outline_button(id: &'static str, label: SharedString) -> gpui::Stateful<gpui::Div> {
    crate::ui::Button::new(id, label).variant(crate::ui::ButtonVariant::Outline)
        .size(crate::ui::ButtonSize::Sm).into_div().text_size(px(12.0)).line_height(px(16.0))
}

fn danger_button(id: &'static str, label: SharedString) -> gpui::Stateful<gpui::Div> {
    crate::ui::Button::new(id, label).variant(crate::ui::ButtonVariant::Destructive)
        .size(crate::ui::ButtonSize::Sm).into_div().text_size(px(12.0)).line_height(px(16.0))
}

/// `{len}/{max}` counter under a field: red at the limit, amber from 85%.
fn counter(len: usize, max: usize) -> AnyElement {
    let color = if len >= max {
        tw::red_400()
    } else if len as f32 >= max as f32 * 0.85 {
        tw::amber_400()
    } else {
        Theme::text_muted()
    };
    div()
        .flex()
        .justify_end()
        .text_size(px(11.0))
        .line_height(px(16.5))
        .text_color(color)
        .child(SharedString::from(format!("{len}/{max}")))
        .into_any_element()
}

/// Web `extractColorsFromImage`: sample the central half of the top and bottom quarters.
fn sample_banner_theme(image: &gpui::RenderImage) -> Option<String> {
    let bytes = image.as_bytes(0)?;
    let size = image.size(0);
    let (width, height) = (size.width.0 as usize, size.height.0 as usize);
    if width == 0 || height == 0 { return None; }
    let sample = |top: usize| {
        let mut sum = [0u32; 3];
        let mut count = 0;
        for y in top..top + 16 {
            for x in (16..48).step_by(4) {
                let offset = ((y * height / 64).min(height - 1) * width + (x * width / 64).min(width - 1)) * 4;
                for channel in 0..3 { sum[channel] += bytes[offset + 2 - channel] as u32; }
                count += 1;
            }
        }
        format!("#{:02x}{:02x}{:02x}", (sum[0] as f32 / count as f32).round() as u8, (sum[1] as f32 / count as f32).round() as u8, (sum[2] as f32 / count as f32).round() as u8)
    };
    Some(format!("{}|{}", sample(0), sample(48)))
}

/// `toLocaleDateString(lang, { year, month: 'long', day })`
fn long_date(iso: &str) -> Option<String> {
    let parsed = chrono::DateTime::parse_from_rfc3339(iso).ok()?.with_timezone(&chrono::Local);
    let ymd = crate::dates::Ymd {
        y: chrono::Datelike::year(&parsed),
        m: chrono::Datelike::month(&parsed),
        d: chrono::Datelike::day(&parsed),
    };
    Some(crate::dates::long_label(ymd))
}

fn short_date(iso: &str) -> Option<String> {
    let parsed = chrono::DateTime::parse_from_rfc3339(iso).ok()?.with_timezone(&chrono::Local);
    Some(crate::dates::date(&parsed, crate::dates::DateStyle::Short))
}

impl HomeView {
    pub(crate) fn settings_profile_columns(&self) -> bool {
        self.viewport_w >= 1024.0
    }

    pub(crate) fn settings_profile_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.settings.as_ref().is_some_and(|s| matches!(s.jump_to_section, Some("email-verification" | "profile-account"))) {
            self.profile_select_section(false, cx);
        }
        let Some((username, email, verified, google, created)) = self.data().map(|data| {
            let me = &data.me;
            (
                me.username.clone(),
                me.email.clone().unwrap_or_default(),
                me.email_verified,
                me.google_linked,
                me.created_at.clone().unwrap_or_default(),
            )
        }) else {
            return div().into_any_element();
        };
        let Some(draft) = self.settings.as_ref().and_then(|s| s.profile.as_ref()) else {
            return div().into_any_element();
        };
        let decorations = draft.decorations;
        let tabs = jubbio_ui::Tabs::new("profile-sections", if decorations { "decorations" } else { "info" })
            .tab_with_icon("info", t("profile.profileInfo"), "icons/solar-user-bold-duotone.svg")
            .tab_with_icon("decorations", t("profile.decorations"), "icons/solar-palette-bold-duotone.svg")
            .settings_grid(2)
            .settings_min_height(32.)
            .on_change(cx.listener(|this, key: &SharedString, _, cx| {
                this.profile_select_section(key.as_ref() == "decorations", cx)
            }));
        let page = crate::user_settings::page::page()
            .gap(24.)
            .column(|column| column.flex_1().min_w_0())
            .culled(tabs);

        let page = if decorations {
            let banner = draft.banner.clone();
            let banner_pick = draft.banner_preview.clone();
            let banner_removed = draft.banner_removed;
            let cover = {
                let block = crate::user_settings::page::cull(window, cx, "profile-cover");
                let body = block.visible.then(|| {
                    let fill = banner_fill(&banner);
                    let me_banner = self.data().and_then(|d| d.me.banner_url.clone()).filter(|_| !banner_removed);
                    let preview_banner: AnyElement = if let Some(preview) = banner_pick.clone() {
                        img(crate::media::cover_crop(&preview, 20.0 / 6.0)).absolute().inset_0().size_full().rounded_t(px(15.0)).object_fit(gpui::ObjectFit::Fill).into_any_element()
                    } else if let Some(stops) = &fill {
                        fill_box(stops, px(15.0)).absolute().inset_0().size_full().into_any_element()
                    } else if let Some(url) = me_banner.as_deref().filter(|u| u.starts_with("http")) {
                        // the picture is cropped to the box ratio so that Fill rounds the visible corners
                        match self.images.get_cover_playing(url, 760, 228, true, cx) {
                            Some(image) => crate::media::picture(image, "profile-cover").absolute().inset_0().size_full().rounded_t(px(15.0)).object_fit(gpui::ObjectFit::Fill).into_any_element(),
                            None => div().into_any_element(),
                        }
                    } else {
                        div()
                            .absolute()
                            .inset_0()
                            .rounded_t(px(15.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(alpha(Theme::surface_inset(), 0.3))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(Theme::text_muted())
                                    .child(SharedString::from(crate::i18n::tr("profile.coverRecommended").to_owned())),
                            )
                            .into_any_element()
                    };
                    let has_banner = banner_pick.is_some() || fill.is_some() || me_banner.as_deref().is_some_and(|u| u.starts_with("http"));
                    let mut presets = div().w_full().min_w_0().flex().flex_wrap().items_center().gap(px(6.0));
                    for (id, _, stops) in BANNER_PRESETS {
                        let selected = banner == *id;
                        let paint: Vec<Rgba> = stops.iter().map(|c| gpui::rgb(*c)).collect();
                        let preset_id = *id;
                        presets = presets.child(
                            div()
                                .id(ElementId::Name(SharedString::from(format!("banner-preset-{id}"))))
                                .size(px(24.0))
                                .flex_none()
                                .rounded_full()
                                .cursor_pointer()
                                .relative()
                                .when(selected, |d| d.child(
                                    div().absolute().inset(px(-3.)).rounded_full().border_2().border_color(Theme::accent_primary()),
                                ))
                                .when(!selected, |d| d.hover(|s| s.border_2().border_color(Theme::border_strong())))
                                .child(swatch(&paint, 24.0))
                                .on_click(cx.listener(move |this, _, _, cx| this.profile_pick_banner_preset(preset_id, cx))),
                        );
                    }
                    let custom_selected = banner.starts_with('#');
                    presets = presets.child(
                        div()
                            .id("banner-preset-custom")
                            .size(px(24.0))
                            .flex_none()
                            .rounded_full()
                            .overflow_hidden()
                            .cursor_pointer()
                            .when(custom_selected, |d| d.border_2().border_color(Theme::accent_primary()))
                            .when(!custom_selected, |d| d.hover(|s| s.border_2().border_color(Theme::border_strong())))
                            .child(if let Some(color) = banner_fill(&banner).and_then(|c| c.first().copied()).filter(|_| custom_selected) {
                                div().size_full().rounded_full().bg(color)
                            } else {
                                custom_color_swatch()
                            })
                            .on_click(cx.listener(|this, event: &gpui::ClickEvent, _, cx| this.profile_open_color_picker(super::user_settings_profile::ColorTarget::Banner, event.position(), cx))),
                    );
                    // `relative aspect-[20/6] cursor-pointer group/banner`
                    let mut banner_box = div()
                        .id("profile-banner-preview")
                        .group("profile-banner")
                        .relative()
                        .w_full()
                        .flex_none()
                        // the card has a real 1px border, so the banner's own top corners use the inner radius (16px - 1px)
                        .overflow_hidden()
                        .rounded_t(px(15.0));
                    banner_box.style().aspect_ratio = Some(20.0 / 6.0);
                    let cover = div().w_full().min_w_0()
                        .child(crate::ui::SectionHeader::new(t("profile.coverImage")).icon("icons/solar-gallery-bold-duotone.svg").description_opt(None::<&str>).mb(12.0).element())
                        .child(
                            div().w_full().min_w_0()
                                .relative()
                                .rounded(px(16.0))
                                .border_1()
                                .border_color(Theme::border_default())
                                .bg(alpha(Theme::surface_overlay(), 0.3))
                                .overflow_hidden()
                                .child(
                                    banner_box
                                        .child(preview_banner)
                                        .child(
                                            div()
                                                .absolute()
                                                .inset_0()
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .gap(px(8.0))
                                                .rounded_t(px(15.0))
                                                .bg(alpha(tw::black(), 0.0))
                                                .group_hover("profile-banner", |s| s.bg(alpha(tw::black(), 0.4)))
                                                .child(
                                                    div()
                                                        .id("profile-banner-change")
                                                        .h(px(28.0))
                                                        .px(px(12.0))
                                                        .flex()
                                                        .items_center()
                                                        .rounded_full()
                                                        .bg(alpha(tw::white(), 0.9))
                                                        .text_size(px(11.0))
                                                        .line_height(px(16.5))
                                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                                        .text_color(alpha(tw::black(), 0.8))
                                                        .cursor_pointer()
                                                        .opacity(0.0)
                                                        .group_hover("profile-banner", |s| s.opacity(1.0))
                                                        .child(if has_banner {
                                                            t("profile.change")
                                                        } else {
                                                            SharedString::from(crate::i18n::tr("profile.coverUploadHint").to_owned())
                                                        })
                                                        .on_click(cx.listener(|this, _, _, cx| this.profile_open_upload(false, cx))),
                                                )
                                                .children(has_banner.then(|| div().id("profile-banner-remove")
                                                    .h(px(28.0)).px(px(12.0)).flex().items_center().rounded_full()
                                                    .bg(alpha(tw::black(), 0.5)).text_size(px(11.0)).text_color(alpha(tw::white(), 0.9))
                                                    .cursor_pointer().opacity(0.0).group_hover("profile-banner", |s| s.opacity(1.0))
                                                    .hover(|s| s.bg(alpha(tw::red_500(), 0.7)))
                                                    .child(t("profile.remove"))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        if let Some(draft) = this.settings.as_mut().filter(|s| !s.saving).and_then(|s| s.profile.as_mut()) {
                                                            draft.banner.clear();
                                                            draft.banner_upload = None;
                                                            draft.banner_preview = None;
                                                            draft.banner_removed = true;
                                                        }
                                                        cx.notify();
                                                    })))),
                                        ),
                                )
                                .child(
                                    div()
                                        .px(px(12.0))
                                        .py(px(10.0))
                                        .border_t_1()
                                        .border_color(Theme::border_subtle())
                                        .child(
                                            div()
                                                .mb(px(8.0))
                                                .text_size(px(11.0))
                                                .line_height(px(16.5))
                                                .text_color(Theme::text_muted())
                                                .child(SharedString::from(crate::i18n::tr("profile.bannerColorDesc").to_owned())),
                                        )
                                        .child(presets),
                                ),
                        );

                    cover.into_any_element()
                });
                block.wrap_isolated(body)
            };
            let effects_section = {
                let block = crate::user_settings::page::cull(window, cx, "profile-effects");
                let body = block.visible.then(|| self.profile_effects_editor(window, cx));
                block.wrap(body)
            };
            let theme_section = {
                let block = crate::user_settings::page::cull(window, cx, "profile-theme_section");
                let body = block.visible.then(|| self.profile_theme_section(cx));
                block.wrap_isolated(body)
            };
            let name_style = {
                let block = crate::user_settings::page::cull(window, cx, "profile-name_style");
                let body = block.visible.then(|| div().w_full().min_w_0().overflow_hidden().child(self.settings_name_style_page(cx)).into_any_element());
                block.wrap_isolated(body)
            };
            let server_tag = {
                let block = crate::user_settings::page::cull(window, cx, "profile-server-tag");
                let body = block.visible.then(|| self.server_tag_picker(cx));
                block.wrap_isolated(body)
            };
            let badges = {
                let block = crate::user_settings::page::cull(window, cx, "profile-badges");
                let body = block.visible.then(|| div().w_full().min_w_0().child(self.settings_badge_page(cx)).into_any_element());
                block.wrap_isolated(body)
            };

            page.culled(cover)
                .child(separator())
                .culled(effects_section)
                .child(separator())
                .culled(theme_section)
                .child(separator())
                .culled(name_style)
                .child(separator())
                .culled(server_tag)
                .child(separator())
                .culled(badges)
        } else {
            let (name_input, bio_input, show_email) =
                (draft.display_name.clone(), draft.bio.clone(), draft.show_email);
            let pronouns_input = draft.pronouns.clone();
            let name_len = name_input.read(cx).text().chars().count();
            let bio_len = bio_input.read(cx).text().chars().count();
            let shown_name = {
                let typed = name_input.read(cx).text().trim().to_owned();
                if typed.is_empty() { username.clone() } else { typed }
            };
            let avatar_pick = draft.avatar_preview.clone();
            let avatar_removed = draft.avatar_removed;
            let avatar_url = self.data().and_then(|d| d.me.avatar_url.clone()).filter(|_| !avatar_removed);

            let picture = {
                let block = crate::user_settings::page::cull(window, cx, "profile-picture");
                let body = block.visible.then(|| {
                    let avatar_face = if let Some(preview) = avatar_pick.clone() {
                        img(preview).size_full().rounded_full().object_fit(gpui::ObjectFit::Cover).into_any_element()
                    } else {
                        self.avatar(avatar_url.as_deref(), &shown_name, 80.0, 18.0, cx)
                    };
                    let picture = div().w_full().min_w_0()
                        .child(crate::ui::SectionHeader::new(t("profile.profilePicture")).icon("icons/solar-user-circle-bold-duotone.svg").description_opt(Some(t("profile.profilePictureDesc"))).mb(8.0).element())
                        .child(
                            div().w_full()
                                .flex()
                                .items_center()
                                .gap(px(16.0))
                                .child(
                                    div()
                                        .id("profile-avatar")
                                        .debug_selector(|| "profile-avatar".into())
                                        .group("profile-avatar")
                                        .relative()
                                        .size(px(80.0))
                                        .flex_none()
                                        .rounded_full()
                                        .overflow_hidden()
                                        .bg(alpha(Theme::surface_overlay(), 0.6))
                                        .cursor_pointer()
                                        .text_color(Theme::text_secondary())
                                        .child(avatar_face)
                                        .child(
                                            div()
                                                .absolute()
                                                .inset_0()
                                                .flex()
                                                .flex_col()
                                                .items_center()
                                                .justify_center()
                                                .gap(px(4.0))
                                                .rounded_full()
                                                .bg(alpha(tw::black(), 0.5))
                                                .opacity(0.0)
                                                .group_hover("profile-avatar", |s| s.opacity(1.0))
                                                .child(icon("icons/lucide-camera.svg", 20.0, tw::white()))
                                                .child(
                                                    div()
                                                        .text_size(px(10.0))
                                                        .line_height(px(15.5))
                                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                                        .text_color(alpha(tw::white(), 0.8))
                                                        .child(t("profile.change")),
                                                ),
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| this.profile_open_upload(true, cx))),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(outline_button("profile-change-avatar", t("profile.changeImage")).on_click(
                                            cx.listener(|this, _, _, cx| this.profile_open_upload(true, cx)),
                                        ))
                                        .children((avatar_url.is_some() || avatar_pick.is_some()).then(|| {
                                            danger_button("profile-remove-avatar", t("profile.remove"))
                                                .on_click(cx.listener(|this, _, _, cx| this.profile_remove_avatar(cx)))
                                        })),
                                ),
                        );

                    picture.into_any_element()
                });
                block.wrap_isolated(body)
            };
            let profile_info = {
                let block = crate::user_settings::page::cull(window, cx, "profile-profile_info");
                let body = block.visible.then(|| {
                    let label = |text: SharedString| {
                        div()
                            .text_size(px(14.0))
                            .line_height(px(19.25))
                            .text_color(Theme::text_tertiary())
                            .child(text)
                    };
                    let profile_info = div().w_full().min_w_0()
                        .child(
                            div().w_full().min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(16.0))
                                .child(
                                    div().w_full().min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(label(t("profile.displayNameLabel")))
                                        .child(crate::ui::Field::new("profile-display-name", &name_input).box_height(48.0))
                                        .child(counter(name_len, DISPLAY_NAME_MAX)),
                                )
                                .child(pronouns_field(&pronouns_input, false, cx))
                                .child(
                                    div().w_full().min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(label(t("profile.aboutMe")))
                                        .child(crate::ui::BioEditor::new("profile-bio", &bio_input))
                                        .child(counter(bio_len, BIO_MAX)),
                                ),
                        );

                    profile_info.into_any_element()
                });
                block.wrap_isolated(body)
            };
            let row_text = |title: SharedString, value: String| {
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(19.25))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .child(title),
                    )
                    .child(
                        div()
                            .mt(px(2.0))
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(Theme::text_tertiary())
                            .child(SharedString::from(value)),
                    )
            };
            let account_info = {
                let mut block = crate::user_settings::page::cull(window, cx, "profile-account_info");
                // The deep link needs a real row to measure, even after a previous visit.
                if let Some(settings) = self.settings.as_mut() {
                    settings.scroll_to_requested_section(window, cx);
                    block.visible |= settings.revealing_verification();
                }
                let target = self.settings.as_ref().and_then(|s| s.verification.as_ref());
                let body = block.visible.then(|| {
                    let masked_email = {
                        let value = if email.is_empty() { "email@example.com".to_owned() } else { email.clone() };
                        if show_email {
                            value
                        } else {
                            let (local, domain) = value.split_once('@').unwrap_or((value.as_str(), ""));
                            let chars: Vec<char> = local.chars().collect();
                            let masked = if chars.len() > 2 {
                                format!("{}{}", chars[..2].iter().collect::<String>(), "•".repeat(chars.len() - 2))
                            } else {
                                "••".to_owned()
                            };
                            format!("{masked}@{domain}")
                        }
                    };
                    let tile = |path: &'static str, tone: Rgba, bg: Rgba| {
                        div()
                            .w(px(36.0))
                            .h(px(36.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(10.0))
                            .bg(bg)
                            .child(icon(path, 18.0, tone))
                    };
                    let unverified = verified == Some(false);
                    let badge = |label: SharedString, color: Rgba| {
                        div()
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(alpha(color, 0.15))
                            .text_size(px(10.0))
                            .line_height(px(15.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(color)
                            .child(label)
                    };
                    let account_info = div().w_full().min_w_0()
                        .child(crate::ui::SectionHeader::new(t("profile.accountInfo")).icon("icons/solar-card-bold-duotone.svg").description_opt(Some(t("profile.accountInfoDesc"))).mb(8.0).element())
                        .child(
                            div()
                                .rounded(px(14.0))
                                .border_1()
                                .border_color(Theme::border_default())
                                .bg(alpha(Theme::surface_overlay(), 0.4))
                                .overflow_hidden()
                                .child(
                                    div()
                                        .px(px(16.0))
                                        .py(px(14.0))
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(12.0))
                                                .child(tile("icons/solar-user-bold-duotone.svg", Theme::text_tertiary(), alpha(Theme::surface_overlay(), 0.6)))
                                                .child(row_text(t("profile.usernameLabel"), format!("@{}", if username.is_empty() { "user" } else { &username }))),
                                        )
                                        .child(
                                            outline_button("profile-edit-username", t("profile.edit"))
                                                .on_click(cx.listener(|this, _, _, cx| this.profile_open_username(cx))),
                                        ),
                                )
                                .child(
                                    div()
                                        .px(px(16.0))
                                        .py(px(14.0))
                                        .border_t_1()
                                        .border_color(Theme::border_default())
                                        .relative()
                                        .child(jubbio_ui::anchor::surface_probe("email-verification"))
                                        .when_some(target.filter(|_| !unverified), |row, t| row.track_focus(&t.focus))
                                        .children(target.and_then(|t| t.ring(0.)))
                                        .when(unverified, |d| d.bg(alpha(tw::amber_500(), 0.03)))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(12.0))
                                                        .child(tile(
                                                            "icons/solar-letter-bold-duotone.svg",
                                                            if unverified { tw::amber_400() } else { Theme::text_tertiary() },
                                                            if unverified { alpha(tw::amber_500(), 0.1) } else { alpha(Theme::surface_overlay(), 0.6) },
                                                        ))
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
                                                                                .text_size(px(14.0))
                                                                                .line_height(px(19.25))
                                                                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                                                                .text_color(Theme::text_secondary())
                                                                                .child(t("profile.emailLabel")),
                                                                        )
                                                                        .child(if unverified {
                                                                            badge(t("profile.emailUnverified"), tw::amber_400())
                                                                        } else {
                                                                            badge(t("profile.emailVerified"), tw::emerald_400())
                                                                        }),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .mt(px(2.0))
                                                                        .text_size(px(12.0))
                                                                        .line_height(px(16.0))
                                                                        .text_color(Theme::text_tertiary())
                                                                        .child(SharedString::from(masked_email)),
                                                                ),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(8.0))
                                                        .children(unverified.then(|| {
                                                            outline_button("profile-verify-email", t("profile.verify"))
                                                                .when_some(target, |button, t| button.track_focus(&t.focus)
                                                                    .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                                                                        if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                                                                            cx.stop_propagation();
                                                                            this.profile_send_email_verification(cx);
                                                                        }
                                                                    })))
                                                                .border_color(alpha(tw::amber_400(), 0.4))
                                                                .text_color(tw::amber_400())
                                                                .on_click(cx.listener(|this, _, _, cx| this.profile_send_email_verification(cx)))
                                                        }))
                                                        .child(if google {
                                                            outline_button("profile-edit-email", t("profile.edit")).opacity(0.5).into_any_element()
                                                        } else {
                                                            outline_button("profile-edit-email", t("profile.edit"))
                                                                .on_click(cx.listener(|this, _, _, cx| this.profile_open_email(cx)))
                                                                .into_any_element()
                                                        })
                                                        .child(
                                                            div()
                                                                .id("profile-toggle-email")
                                                                .h(px(32.0))
                                                                .px(px(8.0))
                                                                .flex()
                                                                .items_center()
                                                                .rounded(px(8.0))
                                                                .text_size(px(12.0))
                                                                .line_height(px(16.0))
                                                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                                                .text_color(Theme::text_secondary())
                                                                .cursor_pointer()
                                                                .hover(|s| s.bg(Theme::interactive_hover()))
                                                                .child(if show_email { t("profile.hide") } else { t("profile.show") })
                                                                .on_click(cx.listener(|this, _, _, cx| {
                                                                    if let Some(draft) = this.settings.as_mut().and_then(|s| s.profile.as_mut()) {
                                                                        draft.show_email = !draft.show_email;
                                                                        cx.notify();
                                                                    }
                                                                })),
                                                        ),
                                                ),
                                        )
                                        .children(google.then(|| {
                                            div()
                                                .mt(px(12.0))
                                                .rounded(px(10.0))
                                                .bg(alpha(tw::amber_500(), 0.08))
                                                .px(px(12.0))
                                                .py(px(10.0))
                                                .child(
                                                    div()
                                                        .text_size(px(12.0))
                                                        .line_height(px(19.5))
                                                        .text_color(alpha(tw::amber_300(), 0.9))
                                                        .child(t("profile.googleLinkedEmailNote")),
                                                )
                                        })),
                                ),
                        );

                    account_info.into_any_element()
                });
                block.wrap_isolated(body)
            };
            let details = {
                let block = crate::user_settings::page::cull(window, cx, "profile-details");
                let body = block.visible.then(|| {
                    let created_long = long_date(&created).unwrap_or_else(|| t("profile.unknown").to_string());
                    let created_short = short_date(&created).unwrap_or_else(|| "—".to_owned());
                    let details = div().w_full()
                        .child(crate::ui::SectionHeader::new(t("profile.accountDetails")).icon("icons/solar-info-circle-bold-duotone.svg").description_opt(Some(t("profile.accountDetailsDesc"))).mb(8.0).element())
                        .child(
                            div().w_full().min_w_0()
                                .rounded(px(10.0))
                                .border_1()
                                .border_color(Theme::border_default())
                                .bg(alpha(Theme::surface_overlay(), 0.4))
                                .p(px(16.0))
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .size(px(40.0))
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(10.0))
                                        .border_1()
                                        .border_color(Theme::border_default())
                                        .bg(alpha(Theme::surface_overlay(), 0.6))
                                        .child(icon("icons/solar-calendar-bold-duotone.svg", 20.0, Theme::text_tertiary())),
                                )
                                .child(row_text(t("profile.accountCreated"), created_long))
                                .child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(4.0))
                                        .rounded(px(8.0))
                                        .border_1()
                                        .border_color(Theme::border_default())
                                        .bg(alpha(Theme::surface_overlay(), 0.6))
                                        .text_size(px(12.0))
                                        .line_height(px(16.0))
                                        .text_color(Theme::text_muted())
                                        .child(SharedString::from(created_short)),
                                ),
                        );

                    details.into_any_element()
                });
                block.wrap_isolated(body)
            };

            page.culled(picture)
                .child(separator())
                .culled(profile_info)
                .child(separator())
                .culled(
                    div().relative()
                        .child(crate::ui::setting_panel::section_anchor("profile-account"))
                        .child(account_info),
                )
                .child(separator())
                .culled(details)
        };
        div().w_full().flex_none().flex().items_start().gap(px(32.))
            .child(page)
            .when(self.settings_profile_columns(), |row| {
                let scroll = self.settings.as_ref().map(|s| s.content_scroll.clone()).unwrap_or_default();
                row.child(div().flex_none().w(px(PREVIEW_WIDTH)).child(crate::ui::setting_panel::aside_spacer(&scroll)))
            })
            .into_any_element()
    }

    pub(crate) fn profile_select_section(&mut self, decorations: bool, cx: &mut Context<Self>) {
        let Some(draft) = self.settings.as_mut().and_then(|s| s.profile.as_mut()) else { return };
        if draft.decorations != decorations {
            draft.decorations = decorations;
            draft.effects.select_tab(draft.effects.tab);
            cx.notify();
        }
    }
}

/// Which colour the colour picker edits.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColorTarget {
    Banner,
    ThemeTop,
    ThemeBottom,
}

impl HomeView {
    /// The Profile Theme (Nexus) section: the two colour swatches around the gradient bar, the hex
    /// readout and the action buttons; locked behind Nexus with the unlock overlay.
    // The picker edits the active draft. An empty server override inherits the account colours.
    pub(crate) fn edited_profile_theme(&self) -> Option<&str> {
        let state = self.settings.as_ref()?;
        match state.active {
            Tab::Profile => Some(&state.profile.as_ref()?.theme),
            Tab::ServerProfiles if self.has_nexus() => {
                let theme = &state.server_profile.as_ref()?.theme;
                if theme.is_empty() { self.data()?.me.profile_theme.as_deref() } else { Some(theme) }
            }
            _ => None,
        }
    }

    fn theme_banner(&self) -> Option<(String, Option<std::sync::Arc<gpui::RenderImage>>)> {
        let state = self.settings.as_ref()?;
        match state.active {
            Tab::Profile => {
                let draft = state.profile.as_ref()?;
                Some((draft.banner.clone(), draft.banner_preview.clone()))
            }
            Tab::ServerProfiles => {
                let draft = state.server_profile.as_ref()?;
                let url = draft.banner.clone().filter(|_| !draft.banner_removed)
                    .or_else(|| self.data()?.me.banner_url.clone()).unwrap_or_default();
                Some((url, draft.banner_upload.as_ref().map(|p| p.preview.clone())))
            }
            _ => None,
        }
    }

    pub(crate) fn profile_theme_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.edited_profile_theme().unwrap_or_default();
        let can_remove = self.settings.as_ref().is_some_and(|state| match state.active {
            Tab::ServerProfiles => state.server_profile.as_ref().is_some_and(|p| !p.theme.is_empty()),
            _ => !theme.is_empty(),
        });
        let has_nexus = self.has_nexus();
        let (c1, c2) = theme.split_once('|').map(|(a, b)| (a.to_owned(), b.to_owned())).unwrap_or_default();
        let top = if c1.is_empty() { "#1a1a2e".to_owned() } else { c1 };
        let bottom = if c2.is_empty() { "#16213e".to_owned() } else { c2 };
        let parse = |hex: &str| banner_fill(hex).and_then(|v| v.first().copied()).unwrap_or(gpui::rgb(0x1a1a2e));
        let (left, right) = (parse(&top), parse(&bottom));
        let has_banner = self.theme_banner().is_some_and(|(url, picked)| !url.is_empty() || picked.is_some());
        let swatch = |id: &'static str, color: Rgba, target: ColorTarget, left_side: bool, cx: &mut Context<Self>| {
            let round = move |d: gpui::Div| if left_side { d.rounded_l(px(13.0)) } else { d.rounded_r(px(13.0)) };
            round(div())
                .id(id)
                .relative()
                .size(px(48.0))
                .flex_none()
                .bg(color)
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .child(round(div().absolute().inset_0().bg(alpha(tw::black(), 0.2))))
                .child(icon("icons/solar-pen-bold.svg", 14.0, tw::white()))
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| this.profile_open_color_picker(target, event.position(), cx)))
        };
        let small_button = |id: &'static str, path: &'static str, tone: Rgba, danger: bool| {
            div()
                .id(id)
                .size(px(28.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(10.0))
                .border_1()
                .cursor_pointer()
                .when(!danger, |d| {
                    d.bg(alpha(Theme::surface_inset(), 0.4)).border_color(Theme::border_default()).hover(|s| s.bg(Theme::interactive_muted()))
                })
                .when(danger, |d| d.bg(alpha(tw::red_500(), 0.1)).border_color(alpha(tw::red_500(), 0.2)).hover(|s| s.bg(alpha(tw::red_500(), 0.15))))
                .child(icon(path, 14.0, tone))
        };
        let readout = format!("{} → {}", top.to_uppercase(), bottom.to_uppercase());
        let body = div()
            .w_full().min_w_0()
            .relative()
            .when(!has_nexus, |d| d.opacity(0.6))
            .child(
                div().w_full().min_w_0()
                    .flex()
                    .items_center()
                    .rounded(px(14.0))
                    .overflow_hidden()
                    .border_1()
                    .border_color(Theme::border_default())
                    .child(swatch("profile-theme-top", left, ColorTarget::ThemeTop, true, cx))
                    .child(div().flex_1().h(px(48.0)).bg(gpui::linear_gradient(
                        90.0,
                        gpui::linear_color_stop(left, 0.0),
                        gpui::linear_color_stop(right, 1.0),
                    )))
                    .child(swatch("profile-theme-bottom", right, ColorTarget::ThemeBottom, false, cx)),
            )
            .child(
                div()
                    .mt(px(10.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.0))
                            .line_height(px(16.5))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(readout)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .children(has_banner.then(|| {
                                small_button("profile-theme-from-banner", "icons/solar-magic-stick-3-bold-duotone.svg", Theme::text_tertiary(), false)
                                    .on_click(cx.listener(|this, _, _, cx| this.profile_theme_from_banner(cx)))
                            }))
                            .child(
                                small_button("profile-theme-random", "icons/lucide-refresh-cw.svg", Theme::text_tertiary(), false)
                                    .on_click(cx.listener(|this, _, _, cx| this.profile_theme_random(cx))),
                            )
                            .children(can_remove.then(|| {
                                small_button("profile-theme-remove", "icons/solar-trash-bin-minimalistic-bold-duotone.svg", tw::red_400(), true)
                                    .on_click(cx.listener(|this, _, _, cx| this.profile_set_theme(String::new(), cx)))
                            })),
                    ),
            )
            .children((!has_nexus).then(|| {
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(14.0))
                    .bg(alpha(Theme::surface_base(), 0.4))
                    .child(
                        div()
                            .id("profile-theme-unlock")
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .px(px(14.0))
                            .py(px(8.0))
                            .rounded_full()
                            .bg(Theme::accent_primary())
                            .text_size(px(11.0))
                            .line_height(px(16.5))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::on_accent_button())
                            .cursor_pointer()
                            .child(icon("icons/solar-lock-bold-duotone.svg", 12.0, Theme::on_accent_button()))
                            .child(t("profile.unlockWithNexus"))
                            .on_click(cx.listener(|this, _, _, cx| this.open_nexus_by_user(cx))),
                    )
            }));
        div().w_full().min_w_0()
            .child(
                crate::ui::SectionHeader::new(t("profile.profileTheme"))
                    .icon("icons/solar-pallete-2-bold-duotone.svg")
                    .chip("NEXUS")
                    .description(t("profile.profileThemeDesc"))
                    .mb(12.0),
            )
            .child(body)
            .into_any_element()
    }

    /// Sets the profile theme (`#rrggbb|#rrggbb` or empty).
    pub(crate) fn profile_set_theme(&mut self, theme: String, cx: &mut Context<Self>) {
        if !self.has_nexus() { return; }
        let Some(state) = self.settings.as_mut() else { return };
        let target = match state.active {
            Tab::Profile => state.profile.as_mut().map(|p| &mut p.theme),
            Tab::ServerProfiles => state.server_profile.as_mut().filter(|p| !p.loading).map(|p| &mut p.theme),
            _ => None,
        };
        if let Some(target) = target {
            *target = theme;
            cx.notify();
        }
    }

    /// `generateRandomTheme`
    fn profile_theme_random(&mut self, cx: &mut Context<Self>) {
        use std::time::{SystemTime, UNIX_EPOCH};
        let seed = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(1);
        let hue = (seed % 360) as f32;
        let (a, b) = (hsl_hex(hue, 0.65, 0.35), hsl_hex((hue + 40.0) % 360.0, 0.6, 0.18));
        self.profile_set_theme(format!("{a}|{b}"), cx);
    }

    /// `generateThemeFromBanner` for a colour or preset banner.
    fn profile_theme_from_banner(&mut self, cx: &mut Context<Self>) {
        if !self.has_nexus() { return; }
        let Some((banner, picked)) = self.theme_banner() else { return };
        if let Some(image) = picked {
            if let Some(theme) = sample_banner_theme(&image) {
                self.profile_set_theme(theme, cx);
            }
            return;
        }
        if let Some(stops) = banner_fill(&banner) {
            let (first, last) = (stops[0], *stops.last().unwrap_or(&stops[0]));
            let hex = |c: Rgba, factor: f32| format!("#{:02x}{:02x}{:02x}", (c.r * 255.0 * factor).round() as u8, (c.g * 255.0 * factor).round() as u8, (c.b * 255.0 * factor).round() as u8);
            let (top_factor, bottom_factor) = if stops.len() == 1 { (0.85, 0.4) } else { (1.0, 1.0) };
            self.profile_set_theme(format!("{}|{}", hex(first, top_factor), hex(last, bottom_factor)), cx);
            return;
        }
        let Some(state) = self.settings.as_ref() else { return };
        let (page, epoch) = (state.page_instance, state.fetch_epoch);
        let original_theme = self.edited_profile_theme().map(str::to_owned);
        cx.spawn(async move |this, cx| {
            for _ in 0..100 {
                let done = this.update(cx, |this, cx| {
                    let Some(state) = this.settings.as_ref() else { return true };
                    if state.page_instance != page || state.fetch_epoch != epoch
                        || this.edited_profile_theme() != original_theme.as_deref()
                        || !matches!(this.theme_banner(), Some((url, None)) if url == banner) { return true; }
                    let image = this.images.get_fit_animated(&banner, 760, cx);
                    let Some(theme) = image.as_deref().and_then(sample_banner_theme) else { return false };
                    this.profile_set_theme(theme, cx);
                    true
                }).unwrap_or(true);
                if done { break; }
                cx.background_executor().timer(std::time::Duration::from_millis(50)).await;
            }
        }).detach();
    }

    pub(crate) fn profile_pick_banner_preset(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(draft) = self.settings.as_mut().and_then(|s| s.profile.as_mut()) {
            if draft.banner == id {
                draft.banner = String::new();
            } else {
                draft.banner = id.to_owned();
                draft.banner_upload = None;
                draft.banner_preview = None;
                draft.banner_removed = true;
            }
            cx.notify();
        }
    }

    pub(crate) fn profile_remove_avatar(&mut self, cx: &mut Context<Self>) {
        if let Some(draft) = self.settings.as_mut().and_then(|s| s.profile.as_mut()) {
            draft.avatar_upload = None;
            draft.avatar_preview = None;
            draft.avatar_removed = true;
            cx.notify();
        }
    }

    pub(crate) fn profile_send_email_verification(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|d| d.session.clone()) else { return };
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::auth::send_email_verification(&api).map(|_| ())
        });
        cx.spawn(async move |this, cx| {
            let ok = work.await.is_ok();
            let _ = this.update(cx, |this, cx| {
                if ok {
                    this.toast(crate::auth::ToastKind::Success, crate::i18n::tr("profile.verificationSent"), "", cx);
                }
            });
        })
        .detach();
    }

    /// Web `handleSave` + `updateProfileFormData`: only the changed fields go out.
    pub(crate) fn settings_save_profile(&mut self, session: crate::C, cx: &mut Context<Self>) {
        if !self.guard_moderation(crate::moderation_ui::Action::ProfileEdit, None, cx) { return; }
        self.profile_sync_effect_access();
        use crate::rest::auth::{AuthAPIUpdateProfileFormDataData, ProfileMedia};
        use crate::rest::settings_model::Patch;
        let owner = self.data().map(|d| d.me.id);
        let generation = self.realtime.generation;
        let Some(draft) = self.settings.as_ref().and_then(|s| s.profile.as_ref()) else { return };
        let editor_id = draft.display_name.entity_id();
        let name = draft.display_name.read(cx).text().to_owned();
        let bio = draft.bio.read(cx).text().to_owned();
        let pronouns = draft.pronouns.read(cx).text().to_owned();
        let upload = |file: &(String, Vec<u8>)| {
            ProfileMedia::File(crate::rest::Upload {
                file_name: file.0.clone(),
                content_type: if file.0.ends_with(".gif") {
                    "image/gif".into()
                } else if file.0.ends_with(".jpg") {
                    "image/jpeg".into()
                } else {
                    "image/png".into()
                },
                bytes: file.1.clone(),
            })
        };
        let [mini_background, avatar_effect, profile_effect] = draft.effects.patch();
        let data = AuthAPIUpdateProfileFormDataData {
            mini_background, avatar_effect, profile_effect,
            display_name: (name != draft.orig_display_name).then(|| name.clone()),
            bio: (bio != draft.orig_bio).then(|| bio.clone()),
            pronouns: (pronouns.trim() != draft.orig_pronouns).then(|| pronouns.trim().to_owned()),
            avatar_url: if let Some(file) = &draft.avatar_upload {
                Some(upload(file))
            } else if draft.avatar_removed {
                Some(ProfileMedia::Text(String::new()))
            } else {
                None
            },
            banner_url: if let Some(file) = &draft.banner_upload {
                Some(upload(file))
            } else if draft.banner != draft.orig_banner || draft.banner_removed {
                Some(ProfileMedia::Text(draft.banner.clone()))
            } else {
                None
            },
            profile_theme: if draft.theme != draft.orig_theme {
                Patch::Set(Some(draft.theme.clone()).filter(|t| !t.is_empty()))
            } else {
                Patch::Unset
            },
        };
        if data.display_name.is_none()
            && data.bio.is_none()
            && data.pronouns.is_none()
            && data.avatar_url.is_none()
            && data.banner_url.is_none()
            && data.profile_theme.is_unset()
            && !draft.effects.dirty()
        {
            return;
        }
        if let Some(state) = self.settings.as_mut() {
            state.saving = true;
        }
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::auth::update_profile_form_data(&api, &data)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.data().map(|d| d.me.id) != owner || this.realtime.generation != generation { return; }
                let current_editor = this.settings.as_ref().and_then(|s| s.profile.as_ref()).is_some_and(|p| p.display_name.entity_id() == editor_id);
                if let Some(state) = this.settings.as_mut().filter(|_| current_editor) {
                    state.saving = false;
                }
                if let Ok(response) = &result {
                    let submitted_name = &name;
                    let submitted_bio = &bio;
                    let submitted_pronouns = &pronouns;
                    let user = &response.user;
                    if let Some(data) = this.data_mut() {
                        data.me.display_name = user.display_name.clone().filter(|s| !s.is_empty());
                        data.me.bio = user.bio.clone().filter(|s| !s.is_empty());
                        data.me.pronouns = user.pronouns.clone().filter(|s| !s.is_empty());
                        data.me.avatar_url = user.avatar_url.clone();
                        data.me.banner_url = user.banner_url.clone();
                        data.me.profile_theme = user.profile_theme.clone().filter(|s| !s.is_empty());
                        data.me.mini_background.clone_from(&user.mini_background);
                        data.me.avatar_effect.clone_from(&user.avatar_effect);
                        data.me.profile_effect.clone_from(&user.profile_effect);
                        crate::name_style::equip(data.me.id, crate::profile_effects::Choices::from_names([
                            user.mini_background.as_deref(),user.avatar_effect.as_deref(),user.profile_effect.as_deref(),
                        ]));
                    }
                    this.invalidate_home_panes(cx);
                    let me = this.data().map(|d| {
                        (
                            d.me.display_name.clone().unwrap_or_default(),
                            d.me.bio.clone().unwrap_or_default(),
                            d.me.pronouns.clone().unwrap_or_default(),
                            d.me.banner_url.clone().unwrap_or_default(),
                            d.me.profile_theme.clone().unwrap_or_default(),
                        )
                    });
                    if let (Some(state), Some((name, bio, pronouns, banner, theme))) = (this.settings.as_mut().filter(|_| current_editor), me) {
                        if let Some(profile) = state.profile.as_mut() {
                            if profile.display_name.read(cx).text() == submitted_name {
                                profile.display_name.update(cx, |input, cx| input.set_text(&name, cx));
                            }
                            if profile.bio.read(cx).text() == submitted_bio {
                                profile.bio.update(cx, |input, cx| input.set_text(&bio, cx));
                            }
                            if profile.pronouns.read(cx).text() == submitted_pronouns {
                                profile.pronouns.update(cx, |input, cx| input.set_text(&pronouns, cx));
                            }
                            profile.orig_pronouns = pronouns;
                            profile.orig_display_name = name;
                            profile.orig_bio = bio;
                            profile.orig_banner = banner.clone();
                            profile.banner = banner;
                            profile.effects.reset();
                            profile.orig_theme = theme.clone();
                            profile.theme = theme;
                            profile.avatar_removed = false;
                            profile.avatar_upload = None;
                            profile.avatar_preview = None;
                            profile.banner_removed = false;
                            profile.banner_upload = None;
                            profile.banner_preview = None;
                        }
                        state.dirty = false;
                    }
                } else if current_editor {
                    this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("settings.saveError"), "", cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn hsl_hex(h: f32, s: f32, l: f32) -> String {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    format!("#{:02x}{:02x}{:02x}", ((r + m) * 255.0) as u8, ((g + m) * 255.0) as u8, ((b + m) * 255.0) as u8)
}
