//! `SectionHeader`: the heading of a settings section (`<div className="flex items-center gap-2">` with a
//! 16px `text-text-tertiary` icon and a `text-base leading-snug font-semibold text-text-secondary` title,
//! then `text-sm leading-snug text-text-muted` description). Every settings page — user, server, channel,
//! category — draws its section heads through this one component.
//!
//! ```ignore
//! SectionHeader::new("Connections")
//!     .icon("icons/solar-link-bold-duotone.svg")
//!     .description("Accounts linked to your profile")
//!     .mb(16.0)
//! ```
use crate::icon;
use crate::theme::{alpha, tw, Theme};
use gpui::{div, prelude::*, px, AnyElement, App, FontWeight, IntoElement, Rgba, SharedString, Window};

/// Title (+ icon, chip) and optional description / notice lines of a settings section.
#[derive(IntoElement)]
pub struct SectionHeader {
    icon: Option<&'static str>,
    title: SharedString,
    description: Option<SharedString>,
    notice: Option<SharedString>,
    chip: Option<SharedString>,
    inks: Option<(Rgba, Rgba)>,
    mb: f32,
    rtl: bool,
    desc_gap: f32,
    action: Option<AnyElement>,
}

impl SectionHeader {
    pub fn new(title: impl AsRef<str>) -> Self {
        Self { icon: None, title: SharedString::from(title.as_ref().to_owned()), description: None, notice: None, chip: None, inks: None, mb: 0.0, rtl: false, desc_gap: 2.0, action: None }
    }

    /// The 16px tertiary icon before the title.
    pub fn rtl(mut self, rtl: bool) -> Self {
        self.rtl = rtl;
        self
    }

    pub fn icon(mut self, path: &'static str) -> Self {
        self.icon = Some(path);
        self
    }

    /// The muted line under the title; an empty text draws nothing.
    pub fn description(mut self, text: impl AsRef<str>) -> Self {
        let text = SharedString::from(text.as_ref().to_owned());
        self.description = (!text.is_empty()).then_some(text);
        self
    }

    /// [`Self::description`] for a value that may be missing.
    pub fn description_opt(mut self, text: Option<impl AsRef<str>>) -> Self {
        self.description = text.map(|text| SharedString::from(text.as_ref().to_owned())).filter(|text| !text.is_empty());
        self
    }

    /// A small amber line under the description (a warning about the section).
    pub fn notice(mut self, text: impl AsRef<str>) -> Self {
        self.notice = Some(SharedString::from(text.as_ref().to_owned()));
        self
    }

    /// [`Self::notice`] for a value that may be missing.
    pub fn notice_opt(mut self, text: Option<impl AsRef<str>>) -> Self {
        self.notice = text.map(|text| SharedString::from(text.as_ref().to_owned()));
        self
    }

    /// A small accent chip next to the title (the "NEXUS" mark of premium sections).
    pub fn chip(mut self, text: impl AsRef<str>) -> Self {
        self.chip = Some(SharedString::from(text.as_ref().to_owned()));
        self
    }

    /// Icon and title colours for a section that is not neutral (the danger zone of the privacy page).
    pub fn inks(mut self, icon: Rgba, title: Rgba) -> Self {
        self.inks = Some((icon, title));
        self
    }

    /// A control at the far end of the title row; it wraps under the title when there is no room.
    pub fn action(mut self, element: impl IntoElement) -> Self {
        self.action = Some(element.into_any_element());
        self
    }

    /// Bottom margin in px (`mb-2` = 8, `mb-3` = 12, `mb-4` = 16 …).
    pub fn mb(mut self, px: f32) -> Self {
        self.mb = px;
        self
    }

    /// Gap between the title row and the description (`mt-0.5` = 2, the default).
    pub fn desc_gap(mut self, px: f32) -> Self {
        self.desc_gap = px;
        self
    }
}

impl RenderOnce for SectionHeader {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let chip = self.chip.map(|text| {
            div()
                .px(px(6.0))
                .py(px(2.0))
                .rounded(px(4.0))
                .bg(alpha(Theme::accent_primary(), 0.15))
                .border_1()
                .border_color(alpha(Theme::accent_border(), 0.3))
                .text_size(px(9.0))
                .line_height(px(13.5))
                .font(crate::theme::inter(FontWeight::BOLD))
                .text_color(Theme::accent_primary_text())
                .child(text)
        });
        let (icon_ink, title_ink) = self.inks.unwrap_or((Theme::text_tertiary(), Theme::text_secondary()));
        let title_row = div()
            .flex()
            .when(self.rtl, |row| row.flex_row_reverse().text_right())
            .items_center()
            .gap(px(8.0))
            .children(self.icon.map(|path| icon(path, 16.0, icon_ink)))
            .child(
                div()
                    .text_size(px(16.0))
                    .line_height(px(22.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(title_ink)
                    .child(self.title),
            )
            .children(chip);
        let desc_gap = self.desc_gap;
        div()
            .w_full()
            .mb(px(self.mb))
            .when(self.rtl, |body| body.text_right())
            .flex()
            .flex_col()
            .child(match self.action {
                Some(action) => div()
                    .flex()
                    .when(self.rtl, |row| row.flex_row_reverse())
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_x(px(12.0))
                    .gap_y(px(4.0))
                    .child(title_row)
                    .child(action),
                None => title_row,
            })
            .children(self.description.map(|text| {
                div()
                    .mt(px(desc_gap))
                    .text_size(px(14.0))
                    .line_height(px(19.25))
                    .text_color(Theme::text_muted())
                    .child(text)
            }))
            .children(self.notice.map(|text| {
                div()
                    .mt(px(4.0))
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(alpha(
                        if Theme::is_dark() { tw::amber_400() } else { tw::amber_600() },
                        if Theme::is_dark() { 0.6 } else { 0.8 },
                    ))
                    .child(text)
            }))
    }
}

impl SectionHeader {
    /// Shorthand for call sites that only need the element.
    pub fn element(self) -> AnyElement {
        self.into_any_element()
    }
}
