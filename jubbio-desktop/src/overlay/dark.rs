//! The overlay always wears the `Dark` palette (zinc neutrals), whatever theme the application uses: it sits over a game, not
//! over the app. The values are the `Dark` ones of `jubbio-ui`'s theme.
use gpui::{rgb, rgba, Rgba};

pub struct Theme;

impl Theme {
    pub fn surface_raised() -> Rgba { rgb(0x141416) }
    pub fn surface_overlay() -> Rgba { rgb(0x1c1c1f) }
    pub fn surface_inset() -> Rgba { rgb(0x27272a) }
    pub fn text_secondary() -> Rgba { rgb(0xd4d4d8) }
    pub fn border_strong() -> Rgba { rgb(0x3f3f46) }
    pub fn accent_primary() -> Rgba { rgb(0x78e609) }
    pub fn accent_primary_text() -> Rgba { rgb(0x78e609) }
    pub fn accent_subtle() -> Rgba { rgba(0x78e60926) }
}
