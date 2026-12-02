//! Shared profile badges, including their loading row and rich tooltip.
//! Fetching and the surrounding profile layout belong to the caller.
use super::tooltip::{self, RichLabel, Side, SimpleTooltip};
use crate::{
    media::Images,
    rest::badge::UserBadge,
    theme::{alpha, Theme},
};
use gpui::{
    div, img, prelude::*, px, AnyElement, App, ElementId, FontWeight, IntoElement, ObjectFit,
    RenderImage, Rgba, SharedString, TextRun, Window,
};
use std::{collections::HashMap, sync::Arc};

const TOOLTIP_MARGIN: f32 = 8.0;

#[derive(IntoElement)]
pub struct UserBadges {
    scope: &'static str,
    user_id: i64,
    badges: Vec<UserBadge>,
    loading: bool,
    skeleton_color: Rgba,
}

impl UserBadges {
    /// `scope` identifies the profile surface, so simultaneous profiles have distinct triggers.
    pub fn new(scope: &'static str, user_id: i64, badges: Vec<UserBadge>, loading: bool) -> Self {
        Self {
            scope,
            user_id,
            badges,
            loading,
            skeleton_color: alpha(Theme::surface_inset(), 0.5),
        }
    }

    pub fn skeleton_color(mut self, color: Rgba) -> Self {
        self.skeleton_color = color;
        self
    }
}

fn localized(map: Option<&HashMap<String, String>>, fallback: &str) -> String {
    let Some(map) = map else { return fallback.to_owned() };
    let language = crate::i18n::language();
    let primary = language.split('-').next().unwrap_or(language);
    map.get(language)
        .or_else(|| map.get(primary))
        .or_else(|| map.get("en"))
        .or_else(|| map.get("tr"))
        .cloned()
        .unwrap_or_else(|| fallback.to_owned())
}

impl RenderOnce for UserBadges {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = format!("{}-badges-{}", self.scope, self.user_id);
        let mut row = div()
            .id(SharedString::from(id.clone()))
            .w_full()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.0));
        if self.loading {
            row = row.children((0..3).map(|_| div().size(px(20.0)).flex_none().rounded_full().bg(self.skeleton_color)));
            return gpui::paint_animation(
                ElementId::Name(SharedString::from(format!("{id}-loading"))), row,
                gpui::PaintAnimation::TrianglePulse { duration: std::time::Duration::from_secs(2), min_opacity: 0.5 })
                .into_any_element();
        }
        let mut images = Images;
        for badge in self.badges {
            let key: SharedString = format!("{}-badge-{}", self.scope, badge.id).into();
            // The same cached 32px image serves both the 20px row and the tooltip.
            let image = badge
                .icon_url
                .as_deref()
                .filter(|url| !url.is_empty())
                .and_then(|url| images.get_fit(url, 32, cx));
            let tip = BadgeTooltip {
                name: localized(badge.name_translations.as_ref(), &badge.name).into(),
                description: localized(
                    badge.description_translations.as_ref(),
                    badge.description.as_deref().unwrap_or_default(),
                )
                .into(),
                image: image.clone(),
            };
            // RenderOnce runs during layout, after the global tooltip layer was constructed.
            // An image/locale change on the hovered badge needs one additional paint.
            if update_badge_label(&key, &tip) {
                window.on_next_frame(|window, _| window.refresh());
            }
            let picture = image
                .map(|image| {
                    img(image)
                        .size(px(20.0))
                        .object_fit(ObjectFit::Contain)
                        .into_any_element()
                })
                .unwrap_or_else(|| {
                    div()
                        .size(px(20.0))
                        .rounded_full()
                        .bg(self.skeleton_color)
                        .into_any_element()
                });
            row = row.child(
                div()
                    .id(SharedString::from(format!("{id}-{}", badge.id)))
                    .size(px(20.0))
                    .flex_none()
                    .cursor_pointer()
                    .rich_tooltip(key, tip.name.clone(), Side::Top, badge_label(&tip))
                    .child(picture),
            );
        }
        row.into_any_element()
    }
}

thread_local! {
    /// The badge whose tooltip is showing, to notice when its image or text changes under the pointer.
    static SHOWN: std::cell::RefCell<Option<(SharedString, BadgeTooltip)>> = const { std::cell::RefCell::new(None) };
}

/// True when the hovered badge's label differs from the one last drawn (one more paint is needed).
fn update_badge_label(key: &SharedString, badge: &BadgeTooltip) -> bool {
    if !tooltip::is_active(key) {
        return false;
    }
    SHOWN.with(|shown| {
        let mut shown = shown.borrow_mut();
        let changed = match shown.as_ref() {
            Some((shown_key, old)) if shown_key == key => {
                old.name != badge.name
                    || old.description != badge.description
                    || match (&old.image, &badge.image) {
                        (Some(old), Some(new)) => !Arc::ptr_eq(old, new),
                        (None, None) => false,
                        _ => true,
                    }
            }
            _ => true,
        };
        if changed {
            *shown = Some((key.clone(), badge.clone()));
        }
        changed
    })
}

/// The badge card as the kit tooltip's rich label.
fn badge_label(badge: &BadgeTooltip) -> RichLabel {
    let badge = badge.clone();
    std::rc::Rc::new(move |window: &Window| {
        let viewport_width = f32::from(window.viewport_size().width);
        let picture = badge
            .image
            .as_ref()
            .map(|image| img(image.clone()).size(px(32.0)).object_fit(ObjectFit::Contain).into_any_element());
        tooltip_popup(window, &badge.name, &badge.description, picture, viewport_width)
    })
}

/// The badge card layout with an icon glyph in place of a badge image (the message header's booster mark).
pub fn icon_label(path: &'static str, color: gpui::Rgba, name: SharedString, description: SharedString) -> RichLabel {
    std::rc::Rc::new(move |window: &Window| {
        let viewport_width = f32::from(window.viewport_size().width);
        let picture = super::icon(path, 32.0, color).into_any_element();
        tooltip_popup(window, &name, &description, Some(picture), viewport_width)
    })
}

#[derive(Clone)]
pub struct BadgeTooltip {
    pub name: SharedString,
    pub description: SharedString,
    pub image: Option<Arc<RenderImage>>,
}

fn wrapped_height(
    window: &Window,
    text: &SharedString,
    size: f32,
    line_height: f32,
    width: f32,
    weight: FontWeight,
) -> f32 {
    let run = TextRun {
        len: text.len(),
        font: crate::theme::inter(weight),
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_text(text.clone(), px(size), &[run], Some(px(width)), None)
        .map(|lines| {
            lines
                .iter()
                .map(|line| (line.wrap_boundaries().len() + 1) as f32 * line_height)
                .sum()
        })
        .unwrap_or(line_height)
}

fn badge_background() -> gpui::Rgba {
    // React: color-mix(in oklab, var(--surface-raised), black 20%). Mixing with
    // black scales all OKLab coordinates by .8, hence linear RGB by .8 cubed.
    let channel = |value: f32| {
        let linear = if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        } * 0.512;
        if linear <= 0.0031308 {
            linear * 12.92
        } else {
            1.055 * linear.powf(1.0 / 2.4) - 0.055
        }
    };
    let surface = Theme::surface_raised();
    gpui::Rgba {
        r: channel(surface.r),
        g: channel(surface.g),
        b: channel(surface.b),
        a: surface.a,
    }
}

fn tooltip_popup(window: &Window, name: &SharedString, description: &SharedString, picture: Option<AnyElement>, viewport_width: f32) -> (AnyElement, f32, f32) {
    // SimpleTooltip px-3/py-1.5 + label p-1/w-36. Its children have 136px usable width.
    let width = 168.0_f32.min((viewport_width - TOOLTIP_MARGIN * 2.0).max(48.0));
    let text_width = (width - 32.0).max(1.0);
    let title_height = wrapped_height(window, name, 12.0, 16.0, text_width, FontWeight::SEMIBOLD);
    let description_height = if description.is_empty() {
        0.0
    } else {
        8.0 + wrapped_height(window, description, 10.0, 12.5, text_width, FontWeight::MEDIUM)
    };
    let height = 20.0 + 32.0 + 8.0 + title_height + description_height;
    let label = div()
        .w_full()
        .px(px(4.0))
        .py(px(4.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(8.0))
        .whitespace_normal()
        .text_center()
        .child(div().size(px(32.0)).flex_none().flex().items_center().justify_center().children(picture))
        .child(
            div()
                .w_full()
                .text_size(px(12.0))
                .line_height(px(16.0))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .child(name.clone()),
        )
        .when(!description.is_empty(), |label| {
            label.child(
                div()
                    .w_full()
                    .text_size(px(10.0))
                    .line_height(px(12.5))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_tertiary())
                    .child(description.clone()),
            )
        });
    (
        div()
            .w(px(width))
            .h(px(height))
            .px(px(12.0))
            .py(px(6.0))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .rounded(px(6.0))
            .bg(badge_background())
            .shadow_lg()
            .text_size(px(13.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(Theme::text_primary())
            .child(label)
            .into_any_element(),
        width,
        height,
    )
}
