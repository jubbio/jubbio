//! Semantic design tokens: `jubbio-native/ui/theme.slint`, which is itself the web app's `src/index.css`.
//!
//! Views never contain a colour literal. They ask `Theme::surface_raised()` & co., so a theme switch
//! (`Theme::set_kind`) recolours the whole app on the next frame. Three palettes exist, like the web:
//! `Dark` (default, zinc neutrals), `DarkV2` (slate neutrals) and `Light`. Tokens the web defines only
//! for the dark theme (status, presence, ring …) fall back to the dark value in the other palettes.
use gpui::{rgba, Rgba};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeKind {
    Dark,
    DarkV2,
    Light,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ColorIntensity {
    #[default]
    Vivid,
    Pastel,
}

/// `0xRRGGBBAA` per token.
#[derive(Clone, Copy)]
pub struct Palette {
    // surfaces (--surface-*)
    pub surface_base: u32,
    pub surface_raised: u32,
    pub surface_overlay: u32,
    pub surface_inset: u32,
    pub surface_scrim: u32,
    // text (--text-*)
    pub text_primary: u32,
    pub text_secondary: u32,
    pub text_tertiary: u32,
    pub text_muted: u32,
    pub text_inverse: u32,
    pub text_on_accent: u32,
    pub text_disabled: u32,
    pub text_link: u32,
    pub text_danger: u32,
    pub muted_foreground: u32,
    // borders
    pub border_default: u32,
    pub border_subtle: u32,
    pub border_strong: u32,
    pub border: u32,
    pub ring: u32,
    // accent (--accent-*)
    pub accent_primary: u32,
    pub accent_primary_hover: u32,
    pub accent_primary_text: u32,
    pub accent_subtle: u32,
    pub accent_border: u32,
    // status
    pub status_success: u32,
    pub status_success_subtle: u32,
    pub status_error: u32,
    pub status_error_subtle: u32,
    pub status_warning: u32,
    pub status_warning_subtle: u32,
    pub status_info: u32,
    pub status_info_subtle: u32,
    pub destructive: u32,
    // interactive (--interactive-*)
    pub interactive_hover: u32,
    pub interactive_active: u32,
    pub interactive_muted: u32,
    // presence
    pub presence_online: u32,
    pub presence_idle: u32,
    pub presence_dnd: u32,
    pub presence_offline: u32,
    // shadcn variables the app scope does not remap to a semantic token (`.dark` / `:root` values).
    // `accent` is the neutral hover surface of ghost/outline buttons, NOT the lime `accent_primary`.
    pub primary: u32,
    pub primary_foreground: u32,
    pub accent: u32,
    pub accent_foreground: u32,
}

/// `.dark` — zinc based neutrals.
const DARK: Palette = Palette {
    surface_base: 0x0a0a0cff,
    surface_raised: 0x141416ff,
    surface_overlay: 0x1c1c1fff,
    surface_inset: 0x27272aff,
    surface_scrim: 0x0a0a0ccc,
    text_primary: 0xfafafaff,
    text_secondary: 0xd4d4d8ff,
    text_tertiary: 0xa1a1aaff,
    text_muted: 0x71717aff,
    text_inverse: 0x0a0a0cff,
    text_on_accent: 0x1a1a1aff,
    text_disabled: 0x52525bff,
    text_link: 0x60a5faff,
    text_danger: 0xf87171ff,
    muted_foreground: 0xa1a1a1ff,
    border_default: 0x27272aff,
    border_subtle: 0x1c1c1fff,
    border_strong: 0x3f3f46ff,
    border: 0xffffff1a,
    ring: 0x737373ff,
    accent_primary: 0x78e609ff,
    accent_primary_hover: 0x62c407ff,
    accent_primary_text: 0x78e609ff,
    accent_subtle: 0x78e60926,
    accent_border: 0x78e60933,
    status_success: 0x2bc46eff,
    status_success_subtle: 0x2bc46e33,
    status_error: 0xd94a2bff,
    status_error_subtle: 0xd94a2b33,
    status_warning: 0xd4a816ff,
    status_warning_subtle: 0xd4a81633,
    status_info: 0x3b6fe6ff,
    status_info_subtle: 0x3b6fe633,
    destructive: 0xf87171ff,
    interactive_hover: 0x1c1c1fff,
    interactive_active: 0x27272aff,
    interactive_muted: 0x1a1a1dff,
    presence_online: 0x23a55aff,
    presence_idle: 0xf0b232ff,
    presence_dnd: 0xed4245ff,
    presence_offline: 0x80848eff,
    primary: 0xe5e5e5ff,
    primary_foreground: 0x171717ff,
    accent: 0x262626ff,
    accent_foreground: 0xfafafaff,
};

/// `[data-theme="dark_v2"]` — slate based neutrals.
const DARK_V2: Palette = Palette {
    surface_base: 0x020618ff,
    surface_raised: 0x0f172bff,
    surface_overlay: 0x1d293dff,
    surface_inset: 0x314158ff,
    surface_scrim: 0x020618cc,
    text_primary: 0xffffffff,
    text_secondary: 0xcad5e2ff,
    text_tertiary: 0x90a1b9ff,
    text_muted: 0x62748eff,
    text_inverse: 0x020618ff,
    border_default: 0x1d293d80,
    border_subtle: 0x1d293d4d,
    border_strong: 0x314158ff,
    interactive_hover: 0x1d293d80,
    interactive_active: 0x1d293db3,
    interactive_muted: 0x1d293d4d,
    ..DARK
};

/// `[data-theme="light"]`.
const LIGHT: Palette = Palette {
    surface_base: 0xf1f5f9ff,
    surface_raised: 0xfafbfdff,
    surface_overlay: 0xe2e8f0ff,
    surface_inset: 0xe2e8f0ff,
    surface_scrim: 0x02061859,
    text_primary: 0x0f172bff,
    text_secondary: 0x314158ff,
    text_tertiary: 0x45556cff,
    text_muted: 0x62748eff,
    text_inverse: 0xffffffff,
    text_on_accent: 0x0a0a0aff,
    border_default: 0xe2e8f0ff,
    border_subtle: 0xf1f5f9ff,
    border_strong: 0xcad5e2ff,
    border: 0x0000001a,
    accent_primary_text: 0x166534ff,
    accent_subtle: 0x78e60930,
    accent_border: 0x78e6094d,
    status_success: 0x16a34aff,
    status_success_subtle: 0xdcfce7ff,
    status_error: 0xdc2626ff,
    status_error_subtle: 0xfee2e2ff,
    status_warning: 0xd97706ff,
    status_warning_subtle: 0xfef3c7ff,
    status_info: 0x2563ebff,
    status_info_subtle: 0xdbeafeff,
    interactive_hover: 0xe2e8f0ff,
    interactive_active: 0xcad5e2ff,
    interactive_muted: 0xf1f5f9ff,
    primary: 0x171717ff,
    primary_foreground: 0xfafafaff,
    accent: 0xf5f5f5ff,
    accent_foreground: 0x171717ff,
    ..DARK
};

static ACTIVE: AtomicU8 = AtomicU8::new(0);
static CUSTOM: OnceLock<Mutex<Option<Palette>>> = OnceLock::new();

fn custom() -> &'static Mutex<Option<Palette>> {
    CUSTOM.get_or_init(|| Mutex::new(None))
}

pub struct Theme;

macro_rules! tokens {
    ($($name:ident),* $(,)?) => {
        $(
            pub fn $name() -> Rgba {
                rgba(Self::palette().$name)
            }
        )*
    };
}

#[allow(dead_code)]
impl Theme {
    /// The two halves of a custom-colour swatch (the web's `surfaceHex` / `hueToHex`): the surface of the mode and the accent.
    pub fn accent_swatch(hue: f32, neutral: bool, dark: bool, pastel: bool) -> (Rgba, Rgba) {
        let kind = if dark { ThemeKind::Dark } else { ThemeKind::Light };
        let intensity = if pastel { ColorIntensity::Pastel } else { ColorIntensity::Vivid };
        let p = accent_palette(kind, hue, intensity, neutral);
        (rgba(p.surface_base), rgba(p.accent_primary))
    }

    /// Colours along the hue circle for a hue slider's track.
    pub fn hue_stops() -> Vec<Rgba> {
        (0..=12).map(|step| {
            let hue = step as f32 * 30.0;
            rgba(oklch(0.72, accent_chroma(hue).min(0.2), hue, 1.0))
        }).collect()
    }

    pub fn kind() -> ThemeKind {
        match ACTIVE.load(Ordering::Relaxed) {
            1 => ThemeKind::DarkV2,
            2 => ThemeKind::Light,
            _ => ThemeKind::Dark,
        }
    }

    pub fn set_kind(kind: ThemeKind) {
        *custom().lock().unwrap() = None;
        ACTIVE.store(
            match kind {
                ThemeKind::Dark => 0,
                ThemeKind::DarkV2 => 1,
                ThemeKind::Light => 2,
            },
            Ordering::Relaxed,
        );
        Self::sync_raised_borders();
    }

    /// Applies the web's full hue palette (`generateFullPalette`). `hue = None` restores the
    /// built-in theme; `neutral` is the web's `-1` hue.
    pub fn set_accent(hue: Option<f32>, intensity: ColorIntensity, neutral: bool) {
        let value = if hue.is_none() && !neutral {
            None
        } else {
            Some(accent_palette(Self::kind(), hue.unwrap_or(0.0), intensity, neutral))
        };
        *custom().lock().unwrap() = value;
        Self::sync_raised_borders();
    }

    /// Tells GPUI which border colours are drawn as the raised edge (the web's `.dev-ui` border rules:
    /// `border-border-default|subtle|strong`, `slate-800` and `slate-700`
    /// (`--input` is `border_strong`). Dark themes only: the edge is white, which a light theme cannot show.
    pub fn sync_raised_borders() {
        let p = Self::palette();
        let mut colors: Vec<gpui::Hsla> = [p.border_default, p.border_subtle, p.border_strong]
            .into_iter()
            .map(|value| gpui::Hsla::from(gpui::rgba(value)))
            .collect();
        colors.extend([0x1e293b_u32, 0x334155].into_iter().map(|value| gpui::Hsla::from(gpui::rgb(value))));
        gpui::set_raised_borders(Self::is_dark(), colors);
    }

    pub fn palette() -> Palette {
        if let Some(custom) = *custom().lock().unwrap() {
            return custom;
        }
        match Self::kind() {
            ThemeKind::Dark => DARK,
            ThemeKind::DarkV2 => DARK_V2,
            ThemeKind::Light => LIGHT,
        }
    }

    /// A detached palette for the server-theme preview; never changes the active application theme.
    pub fn preview_palette(hue: f32, intensity: ColorIntensity, light: bool) -> Palette {
        accent_palette(if light { ThemeKind::Light } else { ThemeKind::Dark }, hue, intensity, false)
    }

    tokens!(
        surface_base,
        surface_raised,
        surface_overlay,
        surface_inset,
        surface_scrim,
        text_primary,
        text_secondary,
        text_tertiary,
        text_muted,
        text_inverse,
        text_on_accent,
        text_disabled,
        text_link,
        text_danger,
        muted_foreground,
        border_default,
        border_subtle,
        border_strong,
        border,
        ring,
        accent_primary,
        accent_primary_hover,
        accent_primary_text,
        accent_subtle,
        accent_border,
        status_success,
        status_success_subtle,
        status_error,
        status_error_subtle,
        status_warning,
        status_warning_subtle,
        status_info,
        status_info_subtle,
        destructive,
        interactive_hover,
        interactive_active,
        interactive_muted,
        presence_online,
        presence_idle,
        presence_dnd,
        presence_offline,
        primary,
        primary_foreground,
        accent,
        accent_foreground,
    );

    /// `dark:` Tailwind variants apply to both dark palettes; unprefixed classes are the light branch.
    pub fn is_dark() -> bool {
        Self::kind() != ThemeKind::Light
    }

    // shadcn variables that the app scope (`[data-app-theme]` in index.css) maps onto semantic tokens.
    /// `--background`.
    pub fn background() -> Rgba {
        Self::surface_base()
    }
    /// `--foreground`.
    pub fn foreground() -> Rgba {
        Self::text_primary()
    }
    /// `--card` and `--popover`.
    pub fn popover() -> Rgba {
        Self::surface_raised()
    }
    /// `--secondary`.
    pub fn secondary() -> Rgba {
        Self::surface_overlay()
    }
    /// `--secondary-foreground`.
    pub fn secondary_foreground() -> Rgba {
        Self::text_primary()
    }
    /// `--muted`.
    pub fn muted() -> Rgba {
        Self::surface_overlay()
    }
    /// `--input`.
    pub fn input() -> Rgba {
        Self::border_strong()
    }

    /// Older name of `destructive`.
    pub fn danger() -> Rgba {
        Self::destructive()
    }

    /// Text selection highlight of the inputs (accent at 25%).
    pub fn selection() -> Rgba {
        alpha(Self::accent_primary(), 0.25)
    }

    /// Semantic foreground on accent buttons (dark ink in both application themes).
    pub fn on_accent_button() -> Rgba {
        Self::text_on_accent()
    }
}

// ---------------------------------------------------------------------------
// Web `generateFullPalette` (src/utils/accentColor.ts)
// ---------------------------------------------------------------------------

fn accent_chroma(hue: f32) -> f32 {
    let h = hue.rem_euclid(360.0);
    if (230.0..=300.0).contains(&h) {
        0.19
    } else if (190.0..230.0).contains(&h) || (300.0..340.0).contains(&h) {
        0.22
    } else {
        0.27
    }
}

fn surface_chroma(hue: f32) -> f32 {
    let h = hue.rem_euclid(360.0);
    if (230.0..=300.0).contains(&h) { 0.04 } else { 0.055 }
}

fn oklch(l: f32, c: f32, h: f32, a: f32) -> u32 {
    let rad = h.to_radians();
    let (sin, cos) = rad.sin_cos();
    let (aa, bb) = (c * cos, c * sin);
    let l_ = l + 0.396_337_78 * aa + 0.215_803_76 * bb;
    let m_ = l - 0.105_561_346 * aa - 0.063_854_17 * bb;
    let s_ = l - 0.089_484_18 * aa - 1.291_485_5 * bb;
    let (l3, m3, s3) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    let r = 4.076_741_7 * l3 - 3.307_711_6 * m3 + 0.230_969_94 * s3;
    let g = -1.268_438 * l3 + 2.609_757_4 * m3 - 0.341_319_38 * s3;
    let b = -0.004_196_086_3 * l3 - 0.703_418_6 * m3 + 1.707_614_7 * s3;
    let channel = |v: f32| {
        let v = v.clamp(0.0, 1.0);
        let v = if v <= 0.003_130_8 {
            12.92 * v
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        (v * 255.0).round().clamp(0.0, 255.0) as u32
    };
    (channel(r) << 24) | (channel(g) << 16) | (channel(b) << 8) | (a.clamp(0.0, 1.0) * 255.0).round() as u32
}

fn accent_palette(kind: ThemeKind, hue: f32, intensity: ColorIntensity, neutral: bool) -> Palette {
    let mut p = match kind {
        ThemeKind::Dark => DARK,
        ThemeKind::DarkV2 => DARK_V2,
        ThemeKind::Light => LIGHT,
    };
    let h = hue.rem_euclid(360.0);
    let pastel = intensity == ColorIntensity::Pastel;
    let sc = if neutral { 0.0 } else { surface_chroma(h) };
    let tc = sc;
    let ac = if neutral { 0.0 } else { accent_chroma(h) };
    let tone = if pastel { (ac * 0.45).min(0.12) } else { ac };
    let (dsm, lsm) = if pastel { (1.5, 3.0) } else { (1.0, 1.4) };
    if kind == ThemeKind::Light {
        p.surface_base = oklch(0.965, sc * 0.3 * lsm, h, 1.0);
        p.surface_raised = oklch(0.978, sc * 0.15 * lsm, h, 1.0);
        p.surface_overlay = oklch(0.935, sc * 0.4 * lsm, h, 1.0);
        p.surface_inset = oklch(0.920, sc * 0.5 * lsm, h, 1.0);
        p.surface_scrim = oklch(0.129, sc, h, 0.35);
        p.text_primary = oklch(0.208, tc * 0.8, h, 1.0);
        p.text_secondary = oklch(0.372, tc * 0.7, h, 1.0);
        p.text_tertiary = oklch(0.446, tc * 0.6, h, 1.0);
        p.text_muted = oklch(0.554, tc * 0.5, h, 1.0);
        p.text_inverse = oklch(0.985, 0.0, h, 1.0);
        p.text_on_accent = if pastel { oklch(0.25, tone.min(0.08), h, 1.0) } else { oklch(0.15, 0.0, h, 1.0) };
        p.border_default = oklch(0.900, sc * 0.5 * lsm, h, 1.0);
        p.border_subtle = oklch(0.940, sc * 0.3 * lsm, h, 1.0);
        p.border_strong = oklch(0.860, sc * 0.7 * lsm, h, 1.0);
        let (l, hover) = if pastel { (0.72, 0.68) } else { (0.60, 0.55) };
        p.accent_primary = oklch(l, if pastel { tone * 1.2 } else { ac.min(0.20) }, h, 1.0);
        p.accent_primary_hover = oklch(hover, if pastel { tone * 1.1 } else { ac.min(0.22) }, h, 1.0);
        p.accent_primary_text = oklch(0.35, tone.min(0.15), h, 1.0);
        p.accent_subtle = oklch(l, if pastel { tone * 1.2 } else { ac.min(0.20) }, h, 0.18);
        p.accent_border = oklch(l, if pastel { tone * 1.2 } else { ac.min(0.20) }, h, 0.30);
        p.interactive_hover = oklch(0.920, sc * 0.5 * lsm, h, 1.0);
        p.interactive_active = oklch(0.880, sc * 0.7 * lsm, h, 1.0);
        p.interactive_muted = oklch(0.950, sc * 0.3 * lsm, h, 1.0);
    } else {
        p.surface_base = oklch(if pastel { 0.16 } else { 0.129 }, sc * dsm, h, 1.0);
        p.surface_raised = oklch(if pastel { 0.23 } else { 0.208 }, sc * dsm, h, 1.0);
        p.surface_overlay = oklch(if pastel { 0.30 } else { 0.279 }, sc * dsm, h, 1.0);
        p.surface_inset = oklch(if pastel { 0.39 } else { 0.372 }, sc * dsm, h, 1.0);
        p.surface_scrim = oklch(0.129, sc, h, 0.80);
        p.text_primary = oklch(0.985, 0.0, h, 1.0);
        p.text_secondary = oklch(0.869, tc * 0.55, h, 1.0);
        p.text_tertiary = oklch(0.704, tc, h, 1.0);
        p.text_muted = oklch(0.554, tc, h, 1.0);
        p.text_inverse = oklch(0.129, sc, h, 1.0);
        p.text_on_accent = oklch(0.15, 0.0, h, 1.0);
        p.border_default = oklch(0.279, sc * dsm, h, 0.5);
        p.border_subtle = oklch(0.279, sc * dsm, h, 0.3);
        p.border_strong = oklch(0.372, sc * dsm, h, 1.0);
        let l = if pastel { 0.80 } else { 0.87 };
        let hover = if pastel { 0.75 } else { 0.82 };
        p.accent_primary = oklch(l, tone, h, 1.0);
        p.accent_primary_hover = oklch(hover, tone.min(0.25), h, 1.0);
        p.accent_primary_text = oklch(l, tone, h, 1.0);
        p.accent_subtle = oklch(l, tone, h, 0.15);
        p.accent_border = oklch(l, tone, h, 0.20);
        p.interactive_hover = oklch(0.279, sc * dsm, h, 0.5);
        p.interactive_active = oklch(0.279, sc * dsm, h, 0.7);
        p.interactive_muted = oklch(0.279, sc * dsm, h, 0.3);
    }
    p
}

#[cfg(test)]
mod tests {
    use super::{oklch, ColorIntensity, Theme, ThemeKind};

    #[test]
    fn custom_palette_changes_the_hue_and_reset_restores() {
        Theme::set_kind(ThemeKind::Dark);
        let base = Theme::surface_base();
        Theme::set_accent(Some(0.0), ColorIntensity::Vivid, false);
        assert_ne!(Theme::surface_base(), base);
        Theme::set_accent(None, ColorIntensity::Vivid, false);
        assert_eq!(Theme::surface_base(), base);
    }

    #[test]
    fn oklch_clamps_to_opaque_rgb() {
        assert_eq!(oklch(1.0, 0.0, 0.0, 1.0), 0xffffffff);
        assert_eq!(oklch(0.0, 0.0, 0.0, 1.0), 0x000000ff);
    }
}



/// `color.with-alpha(a)`: replaces the alpha channel.
pub fn with_alpha(color: Rgba, a: f32) -> Rgba {
    Rgba { a, ..color }
}

/// `color.transparentize(f)`: removes the fraction `f` of the current alpha, so `alpha(c, 0.4)` is
/// `c.transparentize(0.6)`. Prefer this for "`/40`" style Tailwind opacities.
pub fn alpha(color: Rgba, factor: f32) -> Rgba {
    Rgba {
        a: color.a * factor,
        ..color
    }
}

/// `color.darker(f)`: HSV value divided by `1 + f` (Slint's definition).
pub fn darker(color: Rgba, f: f32) -> Rgba {
    let k = 1.0 / (1.0 + f);
    Rgba {
        r: color.r * k,
        g: color.g * k,
        b: color.b * k,
        a: color.a,
    }
}

/// `color-mix(in srgb, a, b p%)`: `p` is the share of `b`.
pub fn mix(a: Rgba, b: Rgba, p: f32) -> Rgba {
    Rgba {
        r: a.r + (b.r - a.r) * p,
        g: a.g + (b.g - a.g) * p,
        b: a.b + (b.b - a.b) * p,
        a: a.a + (b.a - a.a) * p,
    }
}

// ---------------------------------------------------------------------------
// Tailwind palette: the colours the web components use literally (`red-500`, `amber-600` …).
// ---------------------------------------------------------------------------

pub mod tw {
    use gpui::{rgb, Rgba};

    macro_rules! palette {
        ($($name:ident = $hex:expr),* $(,)?) => {
            $(
                #[allow(dead_code)]
                pub fn $name() -> Rgba {
                    rgb($hex)
                }
            )*
        };
    }

    palette!(
        black = 0x000000,
        white = 0xffffff,
        // red
        red_50 = 0xfef2f2,
        red_100 = 0xfee2e2,
        red_200 = 0xfecaca,
        red_300 = 0xfca5a5,
        red_400 = 0xf87171,
        red_500 = 0xef4444,
        red_400_v4 = 0xff6467,
        red_500_v4 = 0xfb2c36,
        red_600 = 0xdc2626,
        red_700 = 0xb91c1c,
        red_800 = 0x991b1b,
        red_900 = 0x7f1d1d,
        // yellow / violet / pink (presence idle, friends header, gift picker)
        yellow_400 = 0xfacc15,
        yellow_500 = 0xeab308,
        violet_300 = 0xc4b5fd,
        violet_400 = 0xa78bfa,
        violet_500 = 0x8b5cf6,
        pink_300 = 0xf9a8d4,
        pink_400 = 0xf472b6,
        pink_500 = 0xec4899,
        // amber
        amber_50 = 0xfffbeb,
        amber_100 = 0xfef3c7,
        amber_200 = 0xfde68a,
        amber_300 = 0xfcd34d,
        amber_400 = 0xfbbf24,
        // sky / rose (slowmode select scale, ChannelGeneralSettings.tsx 777-783)
        sky_400 = 0x38bdf8,
        sky_500 = 0x0ea5e9,
        sky_600 = 0x0284c7,
        rose_400 = 0xfb7185,
        orange_200 = 0xfed7aa,
        orange_300 = 0xfdba74,
        orange_400 = 0xfb923c,
        orange_500 = 0xf97316,
        orange_600 = 0xea580c,
        orange_700 = 0xc2410c,
        amber_500 = 0xf59e0b,
        amber_600 = 0xd97706,
        amber_700 = 0xb45309,
        amber_800 = 0x92400e,
        amber_900 = 0x78350f,
        // green
        green_50 = 0xf0fdf4,
        green_100 = 0xdcfce7,
        green_200 = 0xbbf7d0,
        green_300 = 0x86efac,
        green_400 = 0x4ade80,
        green_500 = 0x22c55e,
        green_600 = 0x16a34a,
        green_700 = 0x15803d,
        green_800 = 0x166534,
        green_900 = 0x14532d,
        // emerald
        emerald_300 = 0x6ee7b7,
        emerald_400 = 0x34d399,
        emerald_500 = 0x10b981,
        emerald_600 = 0x059669,
        emerald_700 = 0x047857,
        emerald_950 = 0x022c22,
        // teal / rose (CommunitySettings.tsx: rules channel card and boost picker)
        teal_200 = 0x99f6e4,
        teal_300 = 0x5eead4,
        teal_900 = 0x134e4a,
        rose_300 = 0xfda4af,
        rose_800 = 0x9f1239,
        rose_900 = 0x881337,
        rose_950 = 0x4c0519,
        teal_400 = 0x2dd4bf,
        teal_500 = 0x14b8a6,
        teal_600 = 0x0d9488,
        teal_700 = 0x0f766e,
        teal_800 = 0x115e59,
        teal_950 = 0x042f2e,
        rose_500 = 0xf43f5e,
        // blue
        blue_50 = 0xeff6ff,
        blue_100 = 0xdbeafe,
        blue_200 = 0xbfdbfe,
        blue_300 = 0x93c5fd,
        indigo_400 = 0x818cf8,
        indigo_500 = 0x6366f1,
        blue_400 = 0x60a5fa,
        blue_500 = 0x3b82f6,
        blue_600 = 0x2563eb,
        blue_700 = 0x1d4ed8,
        blue_800 = 0x1e40af,
        blue_900 = 0x1e3a8a,
        // zinc ("gray" in the Slint theme)
        gray_50 = 0xfafafa,
        gray_100 = 0xf4f4f5,
        gray_200 = 0xe4e4e7,
        gray_300 = 0xd4d4d8,
        gray_400 = 0xa1a1aa,
        gray_500 = 0x71717a,
        gray_600 = 0x52525b,
        gray_700 = 0x3f3f46,
        gray_800 = 0x27272a,
        gray_900 = 0x18181b,
        gray_950 = 0x09090b,
        // slate
        slate_50 = 0xf8fafc,
        slate_100 = 0xf1f5f9,
        slate_200 = 0xe2e8f0,
        slate_300 = 0xcbd5e1,
        slate_400 = 0x94a3b8,
        slate_500 = 0x64748b,
        slate_600 = 0x475569,
        slate_700 = 0x334155,
        slate_800 = 0x1e293b,
        slate_900 = 0x0f172a,
        slate_950 = 0x020617,
        // lime / purple (auth background glows)
        lime_300 = 0xbef264,
        lime_400 = 0xa3e635,
        lime_500 = 0x84cc16,
        lime_600 = 0x65a30d,
        purple_400 = 0xc084fc,
        purple_500 = 0xa855f7,
        cyan_500 = 0x06b6d4,
        // Google's own button text
        google_text = 0x1f1f1f,
    );
}

// ---------------------------------------------------------------------------
// Font helpers — the app's Inter (a variable font whose named instances DirectWrite lists under the family "Inter").
// ---------------------------------------------------------------------------

/// The GPUI [`Font`] for Inter at the requested weight, with tabular figures.
#[inline]
pub fn inter(weight: gpui::FontWeight) -> gpui::Font {
    use gpui::FontStyle;
    // Every weight is asked of the "Inter" family itself (DirectWrite lists the named instances of the variable font under it,
    // and picks the nearest weight). The per-weight family names that used to be asked for ("Inter Black", "Inter Light"…) do not
    // exist there, so text in those weights silently fell back to another font - with other digits and no tabular figures.
    let (family, resolved) = ("Inter", weight);
    gpui::Font {
        family: family.into(),
        // every digit of the app is a tabular one: all numbers have the same width, like the web's `tabular-nums`
        features: tabular_features(),
        fallbacks: None,
        style: FontStyle::Normal,
        weight: resolved,
    }
}

/// Inter's `tnum` feature (`font-variant-numeric: tabular-nums`).
pub fn tabular_features() -> gpui::FontFeatures {
    static FEATURES: std::sync::OnceLock<gpui::FontFeatures> = std::sync::OnceLock::new();
    FEATURES.get_or_init(|| gpui::FontFeatures(std::sync::Arc::new(vec![("tnum".to_owned(), 1)]))).clone()
}

// ---------------------------------------------------------------------------
// Scales. `--radius` is 0.625rem and `@theme inline` derives sm/md/lg/xl from it, so the web's
// `rounded-md` is 8px and `rounded-xl` is 14px (not Tailwind's stock 6 / 12).
// ---------------------------------------------------------------------------

/// Corner radii of the `rounded-*` classes as the web app resolves them.
pub mod radius {
    /// `rounded-xs`
    pub const XS: f32 = 2.0;
    /// `rounded`
    pub const BASE: f32 = 4.0;
    /// `rounded-sm`
    pub const SM: f32 = 6.0;
    /// `rounded-md`
    pub const MD: f32 = 8.0;
    /// `rounded-lg`
    pub const LG: f32 = 10.0;
    /// `rounded-xl`
    pub const XL: f32 = 14.0;
    /// `rounded-2xl`
    pub const XL2: f32 = 16.0;
    /// `rounded-3xl`
    pub const XL3: f32 = 24.0;
}

/// Font sizes of the `text-*` classes.
pub mod text {
    /// `text-xs`
    pub const XS: f32 = 12.0;
    /// `text-sm`
    pub const SM: f32 = 14.0;
    /// `text-base`
    pub const BASE: f32 = 16.0;
    /// `text-lg`
    pub const LG: f32 = 18.0;
    /// `text-xl`
    pub const XL: f32 = 20.0;
    /// `text-2xl`
    pub const XL2: f32 = 24.0;
}

/// The fill of every floating surface (select list, menu, popover, hover card, tooltip): the raised surface,
/// darkened, and always fully opaque so nothing shows through it.
pub fn popup_surface() -> Rgba {
    Rgba { a: 1.0, ..mix_with_black(Theme::surface_raised(), 0.2) }
}

/// DropdownMenuContent mixes the unrounded CSS --surface-raised with 20% black.
/// Keep the original OKLCH coordinates until after the mix, including on light themes.
pub(crate) fn dropdown_surface() -> Rgba {
    if custom().lock().unwrap().is_some() {
        return popup_surface();
    }
    let (lightness, chroma, hue) = match Theme::kind() {
        ThemeKind::Dark => (0.197, 0.006, 285.885),
        ThemeKind::DarkV2 => (0.208, 0.042, 265.755),
        ThemeKind::Light => (0.985, 0.002, 247.839),
    };
    rgba(oklch(lightness * 0.8, chroma * 0.8, hue, 1.0))
}

pub(crate) fn dropdown_text() -> Rgba {
    if Theme::kind() == ThemeKind::Dark && custom().lock().unwrap().is_none() {
        rgba(oklch(0.894, 0.011, 285.823, 1.0))
    } else {
        Theme::text_secondary()
    }
}

/// CSS `color-mix(in oklab, color, black <amount>)`: black is OKLab (0, 0, 0), so every OKLab coordinate is scaled by
/// `1 - amount`, which scales linear RGB by that factor cubed. (`darker` is HSV and leaves the menus visibly lighter
/// than the web's `bg-[color-mix(in_oklab,var(--surface-raised),black_20%)]`.)
pub fn mix_with_black(color: Rgba, amount: f32) -> Rgba {
    let scale = (1.0 - amount).powi(3);
    let channel = |value: f32| {
        let linear = if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) } * scale;
        if linear <= 0.0031308 { linear * 12.92 } else { 1.055 * linear.powf(1.0 / 2.4) - 0.055 }
    };
    Rgba { r: channel(color.r), g: channel(color.g), b: channel(color.b), a: color.a }
}

/// Tailwind's `tabular-nums` (`font-variant-numeric: tabular-nums`): Inter's `tnum` feature, so every digit has the same width
/// (and the "1" gets its flag and foot) like in the web.
pub fn tabular(font: gpui::Font) -> gpui::Font {
    gpui::Font { features: tabular_features(), ..font }
}
