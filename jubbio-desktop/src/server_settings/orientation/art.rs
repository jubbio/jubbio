//! `OnboardingIllustrations.tsx`: the small drawings of the orientation settings. The React SVGs take their colours
//! from theme tokens, so the markup is built with the current palette and rasterised once per palette.
use crate::theme::Theme;
use gpui::{div, prelude::*, px, AnyElement, Rgba};
use std::{cell::RefCell, collections::HashMap, sync::Arc};

pub(super) fn hx(color: Rgba) -> String {
    format!("#{:02x}{:02x}{:02x}", (color.r * 255.0).round() as u8, (color.g * 255.0).round() as u8, (color.b * 255.0).round() as u8)
}

#[derive(Clone, Copy)]
pub(super) enum Art {
    Journey,
    Questions,
    Guide,
    Publish,
}

impl Art {
    fn size(self) -> (f32, f32) {
        match self {
            Art::Journey => (220.0, 180.0),
            _ => (160.0, 100.0),
        }
    }
}

struct Tokens {
    raised: String,
    border: String,
    inset: String,
    overlay: String,
    strong: String,
    secondary: String,
    muted: String,
    base: String,
}

fn svg(art: Art, t: &Tokens, journey: (&str, &str)) -> String {
    let (w, h) = art.size();
    let Tokens { raised, border, inset, overlay, strong, secondary, muted, base } = t;
    let body = match art {
        Art::Journey => format!(
            r##"<circle cx="112" cy="92" r="74" fill="{m}" opacity=".05"/>
<circle cx="112" cy="92" r="57" stroke="{s}" stroke-dasharray="3 7" opacity=".35"/>
<g transform="rotate(-10 70 72)"><rect x="18" y="28" width="110" height="104" rx="20" fill="#dfd5ef"/><rect x="31" y="42" width="29" height="29" rx="10" fill="#7952a0"/><path d="m46 49 2.2 5.8 6.3.3-5 4 1.7 6-5.2-3.6-5.2 3.6 1.7-6-5-4 6.3-.3Z" fill="#dfd5ef"/><rect x="31" y="83" width="72" height="7" rx="3.5" fill="#7952a0" opacity=".55"/><rect x="31" y="99" width="51" height="6" rx="3" fill="#7952a0" opacity=".25"/><circle cx="102" cy="58" r="7" fill="#7952a0" opacity=".2"/></g>
<g transform="rotate(8 154 106)"><rect x="102" y="65" width="102" height="98" rx="20" fill="#d0e3d8"/><path d="m125 83-5 25m18-25-5 25m-16-17h26m-29 10h26" stroke="#41745f" stroke-width="3" stroke-linecap="round"/><rect x="119" y="122" width="65" height="6" rx="3" fill="#41745f" opacity=".55"/><rect x="119" y="136" width="42" height="5" rx="2.5" fill="#41745f" opacity=".25"/></g>
<circle cx="174" cy="35" r="22" fill="#edc9ae"/><path d="m165 35 6 6 12-12" stroke="#93583e" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"/>
<circle cx="37" cy="151" r="15" fill="#f3eddc"/><circle cx="37" cy="147" r="4" fill="#766539"/><path d="M30 157c0-7 14-7 14 0" fill="#766539"/>
<path d="m9 81 2-5 2 5 5 2-5 2-2 5-2-5-5-2Z" fill="#766539"/><circle cx="209" cy="113" r="3" fill="#edc9ae"/>"##,
            m = journey.0,
            s = journey.1
        ),
        Art::Questions => format!(
            r##"<rect x="8" y="12" width="64" height="30" rx="8" fill="{overlay}" stroke="{strong}" stroke-width="1.5"/>
<circle cx="21" cy="27" r="6" fill="{secondary}"/>
<path d="M18 27l2.2 2.2L24.5 25" stroke="{base}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
<rect x="32" y="21" width="30" height="5" rx="2.5" fill="{secondary}" opacity=".7"/>
<rect x="32" y="29" width="22" height="4" rx="2" fill="{muted}" opacity=".6"/>
<rect x="8" y="52" width="64" height="30" rx="8" fill="{raised}" stroke="{border}" stroke-width="1.5"/>
<circle cx="21" cy="67" r="6" fill="{inset}"/>
<rect x="32" y="61" width="30" height="5" rx="2.5" fill="{secondary}" opacity=".4"/>
<rect x="32" y="69" width="22" height="4" rx="2" fill="{muted}" opacity=".4"/>
<path d="M74 27c10 0 8 6 18 6" stroke="{muted}" stroke-width="1.8" stroke-linecap="round" stroke-dasharray="3 3"/>
<path d="M74 27c10 0 8 -12 18 -12" stroke="{muted}" stroke-width="1.8" stroke-linecap="round" stroke-dasharray="3 3"/>
<rect x="94" y="8" width="58" height="16" rx="8" fill="{raised}" stroke="{border}" stroke-width="1.5"/>
<circle cx="105" cy="16" r="3.5" fill="{secondary}"/>
<rect x="113" y="14" width="30" height="4" rx="2" fill="{secondary}" opacity=".6"/>
<rect x="94" y="27" width="58" height="14" rx="7" fill="{overlay}" stroke="{strong}" stroke-width="1.2"/>
<path d="M104 31v7M108 31v7M101.5 33.5h9M101.5 35.5h9" stroke="{secondary}" stroke-width="1.2" stroke-linecap="round"/>
<rect x="111" y="32" width="30" height="4" rx="2" fill="{secondary}" opacity=".7"/>"##
        ),
        Art::Guide => {
            let mut rows = String::new();
            for i in 0..3 {
                let y = 32 + i * 19;
                let done = i < 2;
                rows.push_str(&format!(
                    r##"<rect x="24" y="{y}" width="76" height="14" rx="7" fill="{f}" {s} stroke-width="1"/><circle cx="33" cy="{cy}" r="4.5" fill="{dot}"/>{tick}<rect x="43" y="{by}" width="{bw}" height="4" rx="2" fill="{muted}" opacity=".7"/>"##,
                    f = if done { overlay } else { inset },
                    s = if done { format!(r#"stroke="{strong}""#) } else { String::new() },
                    cy = y + 7,
                    dot = if done { secondary } else { base },
                    tick = if done {
                        format!(r##"<path d="M30.8 {}l1.7 1.7 3-3.2" stroke="{base}" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>"##, y + 7)
                    } else {
                        String::new()
                    },
                    by = y + 5,
                    bw = 44 - i * 6,
                ));
            }
            format!(
                r##"<rect x="14" y="8" width="96" height="84" rx="10" fill="{raised}" stroke="{border}" stroke-width="1.5"/>
<rect x="24" y="17" width="40" height="6" rx="3" fill="{secondary}" opacity=".6"/>{rows}
<path d="M124 8h18a4 4 0 014 4v44l-13-8-13 8V12a4 4 0 014-4z" fill="{secondary}" opacity=".9"/>
<rect x="120" y="66" width="30" height="5" rx="2.5" fill="{inset}"/><rect x="124" y="76" width="22" height="5" rx="2.5" fill="{inset}" opacity=".6"/>"##
            )
        }
        Art::Publish => format!(
            r##"<rect x="8" y="14" width="52" height="68" rx="8" fill="{raised}" stroke="{border}" stroke-width="1.5" stroke-dasharray="4 3"/>
<rect x="16" y="24" width="30" height="5" rx="2.5" fill="{muted}" opacity=".6"/>
<rect x="16" y="35" width="36" height="4" rx="2" fill="{inset}"/><rect x="16" y="43" width="28" height="4" rx="2" fill="{inset}"/><rect x="16" y="51" width="34" height="4" rx="2" fill="{inset}"/>
<path d="M66 48h26" stroke="{muted}" stroke-width="2" stroke-linecap="round"/><path d="M86 41l8 7-8 7" stroke="{muted}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>
<rect x="100" y="14" width="52" height="68" rx="8" fill="{overlay}" stroke="{strong}" stroke-width="1.5"/>
<rect x="108" y="24" width="30" height="5" rx="2.5" fill="{secondary}" opacity=".8"/>
<rect x="108" y="35" width="36" height="4" rx="2" fill="{muted}" opacity=".5"/><rect x="108" y="43" width="28" height="4" rx="2" fill="{muted}" opacity=".5"/>
<circle cx="140" cy="70" r="9" fill="{secondary}"/><path d="M135.5 70l3 3 6-6" stroke="{base}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"##
        ),
    };
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" fill="none">{body}</svg>"#)
}

/// The drawing at `width` x its aspect height, in the palette that is active right now.
pub(super) fn art(kind: Art, width: f32, journey_blue: bool) -> AnyElement {
    thread_local! {
        static CACHE: RefCell<HashMap<String, Arc<gpui::RenderImage>>> = RefCell::new(HashMap::new());
    }
    let tokens = Tokens {
        raised: hx(Theme::surface_raised()),
        border: hx(Theme::border_default()),
        inset: hx(Theme::surface_inset()),
        overlay: hx(Theme::surface_overlay()),
        strong: hx(Theme::border_strong()),
        secondary: hx(Theme::text_secondary()),
        muted: hx(Theme::text_muted()),
        base: hx(Theme::surface_base()),
    };
    // the flow header is drawn on its fixed blue card
    let journey = if journey_blue { ("#a1b0d7".to_owned(), "#d1daf5".to_owned()) } else { (tokens.muted.clone(), tokens.secondary.clone()) };
    let key = format!("{}-{}-{}-{}-{}", kind as u8, tokens.raised, tokens.secondary, tokens.base, journey.0);
    let image = CACHE.with(|cache| {
        if let Some(image) = cache.borrow().get(&key) {
            return Some(image.clone());
        }
        let markup = svg(kind, &tokens, (&journey.0, &journey.1));
        let mut pixels = crate::media::rasterize_svg(markup.as_bytes(), 720)?;
        for pixel in pixels.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        let image = Arc::new(gpui::RenderImage::new([image::Frame::new(pixels)]));
        let mut cache = cache.borrow_mut();
        if cache.len() > 24 {
            cache.clear();
        }
        cache.insert(key, image.clone());
        Some(image)
    });
    let (w, h) = kind.size();
    div()
        .w(px(width))
        .h(px(width * h / w))
        .flex_none()
        .children(image.map(|image| gpui::img(image).size_full().object_fit(gpui::ObjectFit::Contain)))
        .into_any_element()
}
