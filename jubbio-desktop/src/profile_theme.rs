//! Shared profile-theme palette (React `utils/profileTheme.ts` + `ProfileThemeSurface`): the scoped
//! text, surface, border, accent and link colours that profile surfaces use instead of the app
//! tokens. `UserProfileMenu`, the profile modal, the DM profile panel and `UserDetailsPopover` all
//! build their colours from this one type so the theme rules stay in one place.
use crate::theme::{alpha, mix, tw, Theme};
use gpui::{div, prelude::*, px, Div, Rgba};

/// A compact, theme-aware label. Empty values leave no row or margin.
pub(crate) fn pronouns(value: Option<&str>, ink: Rgba) -> Option<Div> {
    let text = value?.trim();
    if text.is_empty() {
        return None;
    }
    Some(div().mt(px(5.0)).min_w_0().flex().child(
        div().min_w_0().max_w_full().rounded(px(6.0)).px(px(7.0)).py(px(2.0))
            .bg(alpha(ink, 0.08)).text_color(alpha(ink, 0.88))
            .text_size(px(12.0)).line_height(px(16.0))
            .font(crate::theme::inter(gpui::FontWeight::MEDIUM))
            .child(text.to_owned()),
    ))
}

/// Default link colours when there is no profile theme (React's `--profile-link` fallback).
const LINK: u32 = 0x60a5fa;
const LINK_HOVER: u32 = 0x93c5fd;

/// Two hex colours (`#rrggbb|#rrggbb`) if the theme is a valid gradient, else `None` — the web's
/// `themeColors`.
fn theme_colors(theme: Option<&str>) -> Option<(Rgba, Rgba)> {
    let theme = theme?;
    let (a, b) = theme.split_once('|')?;
    Some((parse_hex(a)?, parse_hex(b)?))
}

fn parse_hex(hex: &str) -> Option<Rgba> {
    let hex = hex.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |start: usize| u8::from_str_radix(&hex[start..start + 2], 16).ok().map(|value| value as f32 / 255.0);
    Some(Rgba {
        r: channel(0)?,
        g: channel(2)?,
        b: channel(4)?,
        a: 1.0,
    })
}

/// Relative luminance (`profileColorLuminance`).
fn luminance(c: Rgba) -> f32 {
    let lin = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

/// `themeNeedsLightText`: light (white) text when the average endpoint luminance is dark.
fn needs_light_text(colors: (Rgba, Rgba)) -> bool {
    (luminance(colors.0) + luminance(colors.1)) / 2.0 < 0.4
}

/// `themeBubbleBackground`: the top colour mixed 65% toward black, white text on it.
pub(crate) fn bubble_background(colors: (Rgba, Rgba)) -> Rgba {
    mix(colors.0, tw::black(), 0.65)
}

/// Palette for a profile surface: either the profile-theme colours or the application theme tokens.
#[derive(Clone)]
pub(crate) struct Palette {
    pub themed: bool,
    /// Top and bottom of the card gradient.
    pub top: Rgba,
    pub bottom: Rgba,
    pub raised: Rgba,
    pub overlay: Rgba,
    pub inset: Rgba,
    pub line: Rgba,
    pub line_soft: Rgba,
    pub ink: Rgba,
    pub soft: Rgba,
    /// Button hover fill (themed tint 0.12, else `interactive-hover`).
    pub hover: Rgba,
    /// Profile link colour (`--profile-link`) and its hover (`--profile-link-hover`).
    pub link: Rgba,
    pub link_hover: Rgba,
    /// Accent for buttons (themed darker endpoint mixed 55% toward black, else `accent-primary`).
    accent: Rgba,
    /// The two gradient colours of a profile theme (for `at`).
    colors: Option<(Rgba, Rgba)>,
}

impl Palette {
    pub(crate) fn status_background(&self) -> Rgba {
        if self.themed { bubble_background((self.top, self.bottom)) } else { Theme::surface_overlay() }
    }

    pub(crate) fn new(theme: Option<&str>) -> Self {
        match theme_colors(theme) {
            Some((top, bottom)) => {
                let light = needs_light_text((top, bottom));
                let tint = if light { tw::white() } else { tw::black() };
                let accent = if luminance(top) <= luminance(bottom) { top } else { bottom };
                Palette {
                    themed: true,
                    top,
                    bottom,
                    raised: if light { Rgba { r: 0.133, g: 0.145, b: 0.180, a: 1.0 } } else { tw::white() },
                    overlay: alpha(tint, 0.08),
                    inset: alpha(tint, 0.06),
                    line: alpha(tint, 0.22),
                    line_soft: alpha(tint, 0.14),
                    ink: if light { tw::white() } else { Rgba { r: 0.078, g: 0.082, b: 0.102, a: 1.0 } },
                    soft: if light { alpha(tw::white(), 0.9) } else { alpha(tw::black(), 0.75) },
                    hover: alpha(tint, 0.12),
                    link: if light { mix(accent, tw::white(), 0.78) } else { mix(accent, tw::black(), 0.65) },
                    link_hover: if light { tw::white() } else { gpui::rgb(0x14151a) },
                    accent: mix(accent, tw::black(), 0.55),
                    colors: Some((top, bottom)),
                }
            }
            None => Palette {
                themed: false,
                top: Theme::surface_raised(),
                bottom: Theme::surface_raised(),
                raised: Theme::surface_raised(),
                overlay: Theme::surface_overlay(),
                inset: Theme::surface_inset(),
                line: Theme::border_default(),
                line_soft: Theme::border_subtle(),
                ink: Theme::text_primary(),
                soft: Theme::text_tertiary(),
                hover: Theme::interactive_hover(),
                link: gpui::rgb(LINK),
                link_hover: gpui::rgb(LINK_HOVER),
                accent: Theme::accent_primary(),
                colors: None,
            },
        }
    }

    /// `themeTextColors` at `fraction` (0 top .. 1 bottom) of the card gradient: black or white
    /// ink by the luminance of the colour that is under the text, and the softer tone when it stays
    /// readable. Without a profile theme it is the app's own tokens.
    pub(crate) fn at(&self, fraction: f32) -> Palette {
        let Some((top, bottom)) = self.colors else {
            return self.clone();
        };
        let step = (fraction.clamp(0.0, 1.0) * 32.0).floor() / 32.0;
        let under = mix(top, bottom, step);
        let shade = luminance(under);
        let dark = shade < 0.179;
        let foreground = if dark { tw::white() } else { tw::black() };
        let muted = if dark { gpui::rgb(0xe4e6ed) } else { gpui::rgb(0x30343e) };
        let contrast = (luminance(muted).max(shade) + 0.05) / (luminance(muted).min(shade) + 0.05);
        let mut at = self.clone();
        at.ink = foreground;
        at.soft = if contrast >= 4.5 { muted } else { foreground };
        // `ProfileThemeSurface` also rewrites `--profile-link` / `--profile-link-hover` for every
        // link at its own vertical position, so links (and accent text) follow the local text tone
        // rather than the global accent tint.
        at.link = at.soft;
        at.link_hover = at.ink;
        at
    }

    pub(crate) fn accent(&self) -> Rgba {
        self.accent
    }

    /// Profile accents are darkened for white text, while the app accent uses dark text.
    pub(crate) fn on_accent(&self) -> Rgba {
        if self.themed { tw::white() } else { Theme::on_accent_button() }
    }

    pub(crate) fn hover_from(&self, fill: Rgba) -> Rgba {
        if fill != self.accent {
            self.hover
        } else if self.themed {
            mix(fill, tw::black(), 0.10)
        } else {
            Theme::accent_primary_hover()
        }
    }

    /// Secondary text (bot description, bio, mutual label): the softened ink on a theme, the app's
    /// `text-secondary` otherwise.
    pub(crate) fn soft_body(&self) -> Rgba {
        self.secondary()
    }

    /// `soft` on a theme, otherwise the app token with the same role. These are the four text tones
    /// the surfaces used to spell out as `if palette.themed { palette.soft } else { Theme::… }`.
    pub(crate) fn secondary(&self) -> Rgba {
        if self.themed {
            self.soft
        } else {
            Theme::text_secondary()
        }
    }

    pub(crate) fn tertiary(&self) -> Rgba {
        if self.themed {
            self.soft
        } else {
            Theme::text_tertiary()
        }
    }

    pub(crate) fn muted(&self) -> Rgba {
        if self.themed {
            self.soft
        } else {
            Theme::text_muted()
        }
    }

    /// `accent-primary-text` role: the profile link tone on a theme.
    pub(crate) fn accent_text(&self) -> Rgba {
        if self.themed {
            self.link
        } else {
            Theme::accent_primary_text()
        }
    }

    /// Fill of a menu/action key (React `interactive-muted`).
    pub(crate) fn key_bg(&self) -> Rgba {
        if self.themed {
            self.overlay
        } else {
            Theme::interactive_muted()
        }
    }

    /// Text tones for one row of a themed surface, sampled at its vertical position.
    pub(crate) fn row_style(&self, fraction: f32) -> RowStyle {
        let at = self.at(fraction);
        if self.themed {
            RowStyle { ink: at.ink, desc: at.soft, hover: self.hover }
        } else {
            RowStyle { ink: Theme::text_secondary(), desc: Theme::text_tertiary(), hover: Theme::interactive_hover() }
        }
    }
}

/// Title/description/hover tones for a menu row or action.
#[derive(Clone, Copy)]
pub(crate) struct RowStyle {
    pub ink: Rgba,
    pub desc: Rgba,
    pub hover: Rgba,
}
