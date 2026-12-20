//! `ServerGuidePage.tsx` + `GuideView.tsx`: the server guide as a page — a scene behind it, the hero card of the server,
//! the welcome from the person who set it up, the starter tasks and, beside them, what the server is about and the reading
//! pages. The four card palettes of `onboarding.module.css` (light and dark).
use super::*;
use crate::rest::onboarding::OnboardingTaskCompletion;
use gpui::Rgba;

#[derive(Clone, Copy)]
struct Palette {
    primary: Rgba,
    secondary: Rgba,
    muted: Rgba,
    raised: Rgba,
    overlay: Rgba,
    border: Rgba,
    accent: Rgba,
}

const fn c(v: u32) -> Rgba {
    Rgba { r: ((v >> 16) & 255) as f32 / 255.0, g: ((v >> 8) & 255) as f32 / 255.0, b: (v & 255) as f32 / 255.0, a: 1.0 }
}

fn palette(name: &str) -> Palette {
    let dark = Theme::is_dark();
    let p = |t: [u32; 9], d: [u32; 9]| {
        let v = if dark { d } else { t };
        Palette { primary: c(v[0]), secondary: c(v[1]), muted: c(v[3]), raised: c(v[4]), overlay: c(v[5]), border: c(v[7]), accent: c(v[8]) }
    };
    match name {
        "lavender" => p(
            [0x322543, 0x4d3b62, 0x665278, 0x735e85, 0xdfd5ef, 0xcfc0e5, 0xd2c5e6, 0xbdacd4, 0x7952a0],
            [0xf1eaff, 0xd8cbe9, 0xb9a9cf, 0xb3a3c8, 0x2b2538, 0x3a3249, 0x231e2f, 0x54486a, 0xc9a8f0],
        ),
        "mint" => p(
            [0x203a32, 0x38564b, 0x4b695d, 0x527063, 0xd0e3d8, 0xb9d3c5, 0xc0d8ca, 0x9dbdad, 0x3d7259],
            [0xe6f5ed, 0xc2dacd, 0x9cbdae, 0x92b3a3, 0x1f2e29, 0x2c4039, 0x19251f, 0x436055, 0x8fd1b0],
        ),
        "peach" => p(
            [0x4c3025, 0x684538, 0x805c4b, 0x805c4b, 0xedc9ae, 0xdfb797, 0xe2bfa3, 0xcf9f7e, 0x93583e],
            [0xfbeee4, 0xe6cdb9, 0xc4a28b, 0xbf9d86, 0x35271f, 0x473328, 0x2c201a, 0x684f3b, 0xf0a982],
        ),
        _ => p(
            [0x302d25, 0x484438, 0x686253, 0x726c5d, 0xf3eddc, 0xe6dec8, 0xe9e1cf, 0xc9bea5, 0x766539],
            [0xf2efe6, 0xd6d1c2, 0xaaa491, 0xa39d8a, 0x26231d, 0x34312a, 0x1f1d18, 0x4a463a, 0xd9c27a],
        ),
    }
}

fn white(alpha_: f32) -> Rgba {
    Rgba { r: 1.0, g: 1.0, b: 1.0, a: alpha_ }
}

fn mixed(a: Rgba, b: Rgba, t: f32) -> Rgba {
    Rgba { r: a.r * t + b.r * (1.0 - t), g: a.g * t + b.g * (1.0 - t), b: a.b * t + b.b * (1.0 - t), a: 1.0 }
}

/// `.gCard`: the head (icon, title, something on the right) and the body.
fn card(p: Palette, icon_path: &'static str, title: &str, right: Option<AnyElement>, body: AnyElement) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .rounded(px(22.0))
        .bg(p.raised)
        .text_color(p.primary)
        .shadow(vec![gpui::BoxShadow {
            color: gpui::hsla(0.0, 0.0, 0.0, if Theme::is_dark() { 0.3 } else { 0.035 }),
            offset: gpui::point(px(0.0), px(4.0)),
            blur_radius: px(16.0),
            spread_radius: px(0.0),
        }])
        .child(
            div()
                .h(px(60.0))
                .px(px(22.0))
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(crate::ui::icon(icon_path, 21.0, p.accent))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(15.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(p.primary)
                        .child(SharedString::from(title.to_owned())),
                )
                .children(right),
        )
        .child(div().px(px(16.0)).pb(px(16.0)).child(body))
}

/// `.gPill`
fn pill(p: Palette, content: impl IntoElement) -> gpui::Div {
    div()
        .flex_none()
        .pl(px(8.0))
        .pr(px(11.0))
        .py(px(5.0))
        .flex()
        .items_center()
        .gap(px(6.0))
        .rounded_full()
        .bg(p.overlay)
        .text_size(px(12.0))
        .text_color(p.secondary)
        .child(content)
}

/// The small progress ring of the tasks card.
fn ring(p: Palette, done: usize, total: usize) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            use gpui::{point, PathBuilder};
            let centre = bounds.center();
            let radius = 7.0f32;
            let circle = |fraction: f32, color: Rgba, window: &mut gpui::Window| {
                let steps = (64.0 * fraction).ceil().max(1.0) as usize;
                let mut path = PathBuilder::stroke(px(2.4));
                for step in 0..=steps {
                    let t = (step as f32 / steps as f32) * fraction;
                    let angle = -std::f32::consts::FRAC_PI_2 + t * std::f32::consts::TAU;
                    let at = point(centre.x + px(radius * angle.cos()), centre.y + px(radius * angle.sin()));
                    if step == 0 {
                        path.move_to(at);
                    } else {
                        path.line_to(at);
                    }
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            };
            circle(1.0, p.border, window);
            if total > 0 && done > 0 {
                circle((done as f32 / total as f32).min(1.0), p.accent, window);
            }
        },
    )
    .size(px(18.0))
}

/// `.gItem`: a glassy row; `done` dims it.
fn item(p: Palette, id: impl Into<gpui::ElementId>, done: bool, clickable: bool) -> gpui::Stateful<gpui::Div> {
    let accent = p.accent;
    div()
        .id(id)
        .w_full()
        .px(px(12.0))
        .py(px(11.0))
        .flex()
        .items_center()
        .gap(px(12.0))
        .rounded(px(16.0))
        .border_1()
        .border_color(white(0.165))
        .bg(if done {
            white(0.06)
        } else {
            gpui::Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.15 }
        })
        .when(done, |d| d.opacity(0.78))
        .when(clickable, |d| {
            d.cursor_pointer().hover(move |s| s.border_color(mixed(accent, white(0.19), 0.55)).bg(mixed(accent, white(0.19), 0.18)))
        })
}

fn tile(p: Palette, image: Option<AnyElement>, fallback: &'static str) -> gpui::Div {
    div()
        .size(px(40.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(12.0))
        .overflow_hidden()
        .bg(alpha(p.accent, 0.2))
        .child(match image {
            Some(picture) => picture,
            None => crate::ui::icon(fallback, 20.0, p.accent).into_any_element(),
        })
}

/// The empty-state book of `GuideArt`.
fn guide_art(p: Palette) -> AnyElement {
    use std::{cell::RefCell, collections::HashMap, sync::Arc};
    thread_local! {
        static CACHE: RefCell<HashMap<String, Arc<gpui::RenderImage>>> = RefCell::new(HashMap::new());
    }
    let hex = |color: Rgba| format!("#{:02x}{:02x}{:02x}", (color.r * 255.0) as u8, (color.g * 255.0) as u8, (color.b * 255.0) as u8);
    let (overlay, border, muted, accent, raised, shadow) = (hex(Theme::surface_overlay()), hex(Theme::border_default()), hex(Theme::text_muted()), hex(p.accent), hex(Theme::surface_raised()), hex(Theme::text_primary()));
    let key = format!("{overlay}{border}{accent}{raised}");
    let image = CACHE.with(|cache| {
        if let Some(image) = cache.borrow().get(&key) {
            return Some(image.clone());
        }
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 150" width="200" height="150"><ellipse cx="100" cy="140" rx="70" ry="6" fill="{shadow}" opacity=".08"/><g transform="rotate(-4 100 78)"><path d="M100 30c-14-9-34-11-54-6v94c20-5 40-3 54 6Z" fill="{overlay}" stroke="{border}" stroke-width="1.5" stroke-linejoin="round"/><path d="M100 30c14-9 34-11 54-6v94c-20-5-40-3-54 6Z" fill="{overlay}" stroke="{border}" stroke-width="1.5" stroke-linejoin="round"/><rect x="58" y="50" width="34" height="6" rx="3" fill="{muted}" opacity=".35"/><rect x="58" y="68" width="26" height="6" rx="3" fill="{muted}" opacity=".35"/><rect x="58" y="86" width="34" height="6" rx="3" fill="{muted}" opacity=".35"/><rect x="116" y="50" width="28" height="6" rx="3" fill="{muted}" opacity=".35"/><rect x="116" y="68" width="20" height="6" rx="3" fill="{muted}" opacity=".35"/><rect x="116" y="86" width="28" height="18" rx="6" fill="{accent}" opacity=".28"/><path d="M128 22h14v36l-7-5-7 5Z" fill="{accent}"/></g><circle cx="162" cy="96" r="18" fill="{accent}" opacity=".2"/><circle cx="162" cy="96" r="13" fill="{accent}"/><path d="m162 89 2.2 4.6 5 .7-3.6 3.5.9 5-4.5-2.4-4.5 2.4.9-5-3.6-3.5 5-.7Z" fill="{raised}"/><circle cx="30" cy="40" r="2.2" fill="{accent}" opacity=".5"/><circle cx="176" cy="40" r="2" fill="{accent}" opacity=".5"/><circle cx="26" cy="104" r="1.8" fill="{accent}" opacity=".5"/></svg>"##
        );
        let mut pixels = crate::media::rasterize_svg(svg.as_bytes(), 600)?;
        for pixel in pixels.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        let image = Arc::new(gpui::RenderImage::new([image::Frame::new(pixels)]));
        cache.borrow_mut().insert(key, image.clone());
        Some(image)
    });
    div()
        .w(px(200.0))
        .h(px(150.0))
        .children(image.map(|image| gpui::img(image).size_full().object_fit(gpui::ObjectFit::Contain)))
        .into_any_element()
}

/// The scene behind the page: sky wash, hills and pines (the day and night looks follow the theme).
fn scene() -> AnyElement {
    use std::{cell::RefCell, collections::HashMap, sync::Arc};
    thread_local! {
        static CACHE: RefCell<HashMap<bool, Arc<gpui::RenderImage>>> = RefCell::new(HashMap::new());
    }
    let dark = Theme::is_dark();
    let image = CACHE.with(|cache| {
        if let Some(image) = cache.borrow().get(&dark) {
            return Some(image.clone());
        }
        let (range, far, mid, near, forest, sun) = if dark {
            ("#3b4a8c", "#3f3a7a", "#2b3a78", "#1f4a48", "#143632", r##"<circle cx="930" cy="150" r="30" fill="#f6efd6"/><circle cx="920" cy="141" r="6" fill="#cfc7a8" opacity=".55"/>"##)
        } else {
            ("#7f93c4", "#9a86c8", "#86a7d4", "#7fb59a", "#4f8a72", r##"<circle cx="930" cy="150" r="30" fill="#ffe3b0"/><circle cx="930" cy="150" r="42" fill="none" stroke="#ffe3b0" stroke-width="2" opacity=".5"/>"##)
        };
        let mut pines = String::new();
        for (x, y, k) in [(30.0, 538.0, 1.1), (78.0, 546.0, 0.8), (120.0, 536.0, 1.3), (176.0, 548.0, 0.7), (240.0, 540.0, 1.0), (330.0, 548.0, 0.75), (420.0, 542.0, 0.95), (610.0, 550.0, 0.7), (700.0, 544.0, 1.05), (790.0, 548.0, 0.8), (880.0, 538.0, 1.25), (940.0, 548.0, 0.75), (1010.0, 540.0, 1.0), (1080.0, 546.0, 0.85), (1150.0, 536.0, 1.2)] {
            pines.push_str(&format!(
                r#"<g transform="translate({x} {y}) scale({k})"><path d="M0 -46C3 -38 9 -30 11 -24H5C8 -19 12 -13 14 -8H-14C-12 -13 -8 -19 -5 -24H-11C-9 -30 -3 -38 0 -46Z"/><rect x="-2" y="-8" width="4" height="8" rx="1"/></g>"#
            ));
        }
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 600" width="1200" height="600">{sun}<path d="M0 410C60 380 100 330 150 332S230 380 280 340S360 270 410 270S500 340 560 372S650 330 700 318S790 300 840 330S920 380 980 350S1070 300 1120 310S1180 340 1200 350V600H0Z" fill="{range}" opacity=".6"/><path d="M0 450C110 410 190 392 300 418S470 468 600 432S820 360 960 396S1130 450 1200 428V600H0Z" fill="{far}" opacity=".65"/><path d="M0 492C150 458 260 452 390 478S600 520 740 488S960 440 1080 462S1170 488 1200 480V600H0Z" fill="{mid}" opacity=".75"/><path d="M0 538C170 514 310 510 450 528S700 560 850 536S1070 508 1200 530V600H0Z" fill="{near}" opacity=".85"/><g fill="{forest}" opacity=".9">{pines}</g></svg>"##
        );
        let mut pixels = crate::media::rasterize_svg(svg.as_bytes(), 1200)?;
        for pixel in pixels.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        let image = Arc::new(gpui::RenderImage::new([image::Frame::new(pixels)]));
        cache.borrow_mut().insert(dark, image.clone());
        Some(image)
    });
    let sky = if dark { c(0x27367a) } else { c(0x9ec1ec) };
    div()
        .absolute()
        .inset_0()
        .bg(gpui::linear_gradient(
            180.0,
            gpui::linear_color_stop(alpha(sky, 0.28), 0.0),
            gpui::linear_color_stop(alpha(sky, 0.0), 0.72),
        ))
        .children(image.map(|image| gpui::img(image).absolute().inset_0().size_full().object_fit(gpui::ObjectFit::Cover).opacity(0.42)))
        .into_any_element()
}

impl HomeView {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn member_guide_page(
        &mut self,
        guild: &crate::app_api::GuildSummary,
        data: &onboarding::OnboardingData,
        channels: Vec<crate::app_api::Channel>,
        author: Option<(String, Option<String>)>,
        scroll: ScrollHandle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let guide = data.config.guide.clone();
        let me_name = self.data().map(|d| d.me.display_name.clone().unwrap_or_else(|| d.me.username.clone())).unwrap_or_default();
        let welcome = guide.welcome.replace("[@username]", &me_name);
        let done_ids = data.state.completed_task_ids.clone();
        let description = self
            .guild_rows
            .get(&guild.id)
            .and_then(|row| row["description"].as_str())
            .filter(|d| !d.is_empty())
            .map(str::to_owned);
        let name_of = |id: &str| channels.iter().find(|ch| ch.id == id).map(|ch| ch.name.clone());
        let avatar_of = |id: &str| channels.iter().find(|ch| ch.id == id).and_then(|ch| ch.avatar_url.clone());
        let resource_ids: Vec<String> = guide.resource_channel_ids.iter().filter(|id| channels.iter().any(|ch| &ch.id == *id)).cloned().collect();
        // Each group restarts CSS --i at zero. Only the longest visible group sets the deadline.
        let rows = guide.tasks.len().max(resource_ids.len()).max(usize::from(!guide.welcome.is_empty()));
        let entrance = self.route_motion.guide(rows);
        let empty = guide.welcome.is_empty() && guide.tasks.is_empty() && resource_ids.is_empty() && description.is_none();
        let t = crate::i18n::tr;
        let cream = palette("cream");
        let banner = guide.banner_url.clone().filter(|u| !u.is_empty()).or_else(|| guild.banner_url.clone().filter(|u| !u.is_empty()));

        // ---- hero ----
        let hero_card = palette("cream");
        let banner_el = div()
            .h(px(200.0))
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded_t(px(22.0))
            .overflow_hidden()
            .bg(Theme::surface_overlay())
            .child(match banner.as_deref().and_then(|url| self.images.get_cover(url, 1120, 200, cx)) {
                Some(image) => crate::media::picture(image, "guide-banner").size_full().object_fit(gpui::ObjectFit::Fill).rounded_t(px(22.0)).into_any_element(),
                None => crate::ui::icon("icons/solar-book-bold-duotone.svg", 48.0, alpha(Theme::text_tertiary(), 0.3)).into_any_element(),
            });
        let avatar = div()
            .size(px(96.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(24.0))
            .border_4()
            .border_color(hero_card.raised)
            .overflow_hidden()
            .bg(Theme::surface_overlay())
            .text_size(px(32.0))
            .font(crate::theme::inter(FontWeight::SEMIBOLD))
            .text_color(Theme::text_primary())
            .shadow(vec![gpui::BoxShadow {
                color: gpui::hsla(0.0, 0.0, 0.0, 0.12),
                offset: gpui::point(px(0.0), px(6.0)),
                blur_radius: px(18.0),
                spread_radius: px(0.0),
            }])
            .child(match guild.avatar_url.as_deref().filter(|u| !u.is_empty()).and_then(|url| self.remote_picture(url, 192, None, 0.0, cx)) {
                Some(picture) => picture,
                None => div().child(guild.name.chars().next().map(|ch| ch.to_uppercase().to_string()).unwrap_or_default()).into_any_element(),
            });
        let hero = div()
            .pb(px(20.0))
            .flex()
            .flex_col()
            .rounded(px(22.0))
            .bg(hero_card.raised)
            .child(banner_el)
            .child(
                div()
                    .mt(px(-42.0))
                    .px(px(24.0))
                    .flex()
                    .items_end()
                    .gap(px(18.0))
                    .child(avatar)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .pt(px(56.0))
                            .pb(px(2.0))
                            .child(
                                div()
                                    .text_size(px(24.0))
                                    .line_height(px(29.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(hero_card.primary)
                                    .child(SharedString::from(guild.name.clone())),
                            )
                            .child(div().mt(px(4.0)).text_size(px(13.0)).line_height(px(20.0)).text_color(hero_card.muted).child(t("orientation.guideIntro"))),
                    )
                    .children(guild.member_count.map(|count| {
                        div().pb(px(2.0)).child(pill(
                            hero_card,
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(crate::ui::icon("icons/solar-users-group-rounded-bold-duotone.svg", 16.0, hero_card.secondary))
                                .child(crate::i18n::format("orientation.guideMemberCount", &[("count", &count.to_string())])),
                        ))
                    })),
            );

        // ---- welcome ----
        let lavender = palette("lavender");
        let welcome_card = (!guide.welcome.is_empty()).then(|| {
            card(
                lavender,
                "icons/solar-hand-stars-bold-duotone.svg",
                t("orientation.guideWelcome"),
                None,
                item(lavender, "ss-guide-welcome", false, false)
                    .items_start()
                    .gap(px(14.0))
                    .p(px(16.0))
                    .child(
                        div()
                            .size(px(40.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .overflow_hidden()
                            .bg(lavender.overlay)
                            .shadow(vec![
                                gpui::BoxShadow { color: lavender.raised.into(), offset: gpui::point(px(0.0), px(0.0)), blur_radius: px(0.0), spread_radius: px(3.0) },
                                gpui::BoxShadow { color: alpha(lavender.accent, 0.4).into(), offset: gpui::point(px(0.0), px(0.0)), blur_radius: px(0.0), spread_radius: px(5.0) },
                            ])
                            .child(match author.as_ref().and_then(|a| a.1.clone()).filter(|u| !u.is_empty()).and_then(|url| self.remote_picture(&url, 80, None, 20.0, cx)) {
                                Some(picture) => picture,
                                None => crate::ui::icon("icons/solar-hand-stars-bold-duotone.svg", 20.0, lavender.accent).into_any_element(),
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .children(author.as_ref().map(|a| {
                                div()
                                    .mb(px(4.0))
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(lavender.primary)
                                    .child(SharedString::from(a.0.clone()))
                            }))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .line_height(px(23.0))
                                    .text_color(lavender.secondary)
                                    .child(SharedString::from(welcome.clone())),
                            ),
                    )
                    .map(|row| entrance.item(0, row)),
            )
        });

        // ---- tasks ----
        let tasks_card = (!guide.tasks.is_empty()).then(|| {
            let total = guide.tasks.len();
            let done = guide.tasks.iter().filter(|task| done_ids.contains(&task.id)).count();
            let all_done = done == total;
            let mut list = div().flex().flex_col().gap(px(8.0));
            for (index, task) in guide.tasks.iter().enumerate() {
                let finished = done_ids.contains(&task.id);
                let target = name_of(&task.channel_id);
                let channel_id = task.channel_id.clone();
                let message = task.completion == Some(OnboardingTaskCompletion::Message);
                list = list.child(
                    item(cream, SharedString::from(format!("ss-guide-task-{}", task.id)), finished, true)
                        .on_click(cx.listener(move |this, _, _, cx| this.open_orientation_channel(&channel_id, cx)))
                        .child(
                            div()
                                .size(px(22.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .border_2()
                                .border_color(cream.accent)
                                .when(finished, |d| d.bg(cream.accent))
                                .children(finished.then(|| crate::ui::icon("icons/lucide-check.svg", 14.0, cream.raised))),
                        )
                        .child(tile(
                            cream,
                            task.icon_url.as_deref().filter(|u| !u.is_empty()).and_then(|url| self.remote_picture(url, 80, None, 12.0, cx)),
                            if message { "icons/solar-chat-round-dots-bold-duotone.svg" } else { "icons/solar-compass-bold-duotone.svg" },
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .items_start()
                                .gap(px(3.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .line_height(px(19.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(if finished { cream.muted } else { cream.primary })
                                        .when(finished, |d| d.line_through())
                                        .child(SharedString::from(task.title.clone())),
                                )
                                .when(!task.description.is_empty(), |d| {
                                    d.child(div().text_size(px(12.0)).line_height(px(18.0)).text_color(cream.secondary).child(SharedString::from(task.description.clone())))
                                })
                                .children(target.map(|target| {
                                    div()
                                        .mt(px(2.0))
                                        .px(px(8.0))
                                        .py(px(2.0))
                                        .rounded_full()
                                        .bg(cream.overlay)
                                        .text_size(px(11.0))
                                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                        .text_color(cream.secondary)
                                        .child(crate::i18n::format(
                                            if message { "orientation.taskHintMessage" } else { "orientation.taskHintVisit" },
                                            &[("channel", &target)],
                                        ))
                                })),
                        )
                        .child(crate::ui::icon("icons/lucide-arrow-right.svg", 16.0, cream.muted))
                        .map(|row| entrance.item(index, row)),
                );
            }
            card(
                cream,
                if all_done { "icons/solar-check-circle-bold-duotone.svg" } else { "icons/solar-rocket-2-bold-duotone.svg" },
                t("orientation.tasks"),
                Some(
                    pill(
                        cream,
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(ring(cream, done, total))
                            .child(div().font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(cream.primary).child(done.to_string()))
                            .child(format!("/ {total}")),
                    )
                    .into_any_element(),
                ),
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .mb(px(12.0))
                            .h(px(6.0))
                            .rounded_full()
                            .bg(cream.overlay)
                            .overflow_hidden()
                            .child(div().h_full().w(gpui::relative(done as f32 / total as f32)).rounded_full().bg(cream.accent)),
                    )
                    .child(
                        div()
                            .mb(px(12.0))
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .text_color(cream.secondary)
                            .child(t(if all_done { "orientation.starterAllDone" } else { "orientation.starterIntro" })),
                    )
                    .child(list)
                    .into_any_element(),
            )
        });

        // ---- about + resources ----
        let mint = palette("mint");
        let about_card = description.clone().map(|text| {
            card(
                mint,
                "icons/solar-info-circle-bold-duotone.svg",
                t("orientation.aboutServer"),
                None,
                div().text_size(px(14.0)).line_height(px(23.0)).text_color(mint.secondary).child(SharedString::from(text)).into_any_element(),
            )
        });
        let peach = palette("peach");
        let resources_card = (!resource_ids.is_empty()).then(|| {
            let mut list = div().flex().flex_col().gap(px(8.0));
            for (index, id) in resource_ids.iter().enumerate() {
                let meta = guide.resources.iter().find(|r| &r.channel_id == id);
                let icon_url = meta.and_then(|m| m.icon_url.clone()).filter(|u| !u.is_empty()).or_else(|| avatar_of(id));
                let title = meta.map(|m| m.title.clone()).filter(|t| !t.is_empty()).or_else(|| name_of(id)).unwrap_or_default();
                let channel_id = id.clone();
                list = list.child(
                    item(peach, SharedString::from(format!("ss-guide-resource-{id}")), false, true)
                        .on_click(cx.listener(move |this, _, _, cx| this.open_orientation_channel(&channel_id, cx)))
                        .child(tile(peach, icon_url.as_deref().and_then(|url| self.remote_picture(url, 80, None, 12.0, cx)), "icons/solar-book-bookmark-bold-duotone.svg"))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .items_start()
                                .gap(px(3.0))
                                .child(div().text_size(px(14.0)).line_height(px(19.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(peach.primary).child(SharedString::from(title)))
                                .children(meta.filter(|m| !m.description.is_empty()).map(|m| {
                                    div().max_h(px(36.0)).overflow_hidden().text_size(px(12.0)).line_height(px(18.0)).text_color(peach.secondary).child(SharedString::from(m.description.clone()))
                                })),
                        )
                        .child(crate::ui::icon("icons/lucide-arrow-right.svg", 16.0, peach.muted))
                        .map(|row| entrance.item(index, row)),
                );
            }
            card(
                peach,
                "icons/solar-book-bookmark-bold-duotone.svg",
                t("orientation.resources"),
                Some(pill(peach, div().font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(peach.primary).child(resource_ids.len().to_string())).into_any_element()),
                list.into_any_element(),
            )
        });

        let main = if empty {
            div()
                .mt(px(20.0))
                .min_h(px(300.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .py(px(24.0))
                .text_center()
                .child(guide_art(cream))
                .child(div().max_w(px(280.0)).text_size(px(14.0)).line_height(px(22.0)).text_color(Theme::text_secondary()).child(t("orientation.guideEmpty")))
                .into_any_element()
        } else {
            div()
                .mt(px(20.0))
                .flex()
                .items_start()
                .gap(px(20.0))
                .child(div().flex_1().min_w_0().flex().flex_col().gap(px(20.0)).children(welcome_card).children(tasks_card))
                .child(div().w(px(320.0)).flex_none().flex().flex_col().gap(px(20.0)).children(about_card).children(resources_card))
                .into_any_element()
        };

        div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(scene())
            .child(
                div()
                    .id("guild-orientation-guide")
                    .relative()
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .child(
                        div()
                            .w_full()
                            .max_w(px(1120.0))
                            .mx_auto()
                            .px(px(24.0))
                            .pt(px(20.0))
                            .pb(px(40.0))
                            .flex()
                            .flex_col()
                            .child(hero)
                            .child(main),
                    ),
            )
            .into_any_element()
    }
}
