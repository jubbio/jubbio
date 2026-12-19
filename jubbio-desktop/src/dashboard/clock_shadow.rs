//! GPUI text has no CSS text-shadow. Rasterize only the shadow mask when
//! the displayed minute or font size changes. The digits remain native text.
use super::*;
use resvg::tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};
use std::{cell::RefCell, sync::Arc};
use ttf_parser::{Face, OutlineBuilder};

struct Pen(PathBuilder);
impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }
    fn quad_to(&mut self, x: f32, y: f32, a: f32, b: f32) {
        self.0.quad_to(x, y, a, b);
    }
    fn curve_to(&mut self, x: f32, y: f32, a: f32, b: f32, c: f32, d: f32) {
        self.0.cubic_to(x, y, a, b, c, d);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

const PAD: f32 = 18.;
fn mask(time: &str, em: f32) -> Option<Arc<gpui::RenderImage>> {
    let mut face = Face::parse(include_bytes!("../../assets/fonts/inter/Inter-Variable.ttf"), 0).ok()?;
    let temp = time.ends_with('°');
    let _ = face.set_variation(ttf_parser::Tag::from_bytes(b"wght"), if temp { 300. } else { 500. });
    let scale = em / face.units_per_em() as f32;
    let advance = |ch| face.glyph_hor_advance(face.glyph_index(ch)?).map(|v| v as f32 * scale);
    let digit = advance('0')?;
    let width = (em * time.chars().count() as f32 + 2. * PAD).ceil() as u32;
    let height = (em + 2. * PAD).ceil() as u32;
    let mut pixels = Pixmap::new(width, height)?;
    let mut x = PAD;
    let baseline = PAD + em * 0.835 + 1.;
    for ch in time.chars() {
        let natural = advance(ch)?;
        let step = if ch.is_ascii_digit() { digit } else { natural };
        let mut pen = Pen(PathBuilder::new());
        face.outline_glyph(face.glyph_index(ch)?, &mut pen);
        if let Some(shape) = pen.0.finish() {
            let tx = Transform::from_row(scale, 0., 0., -scale, x + (step - natural) * 0.5, baseline);
            pixels.fill_path(&shape, &Paint::default(), FillRule::Winding, tx, None);
        }
        x += step - em * if temp { 0.05 } else { 0.06 };
    }
    let alpha = image::GrayImage::from_fn(width, height, |x, y| image::Luma([pixels.pixel(x, y).unwrap().alpha()]));
    let sharp = image::imageops::blur(&alpha, 1.5);
    let soft = image::imageops::blur(&alpha, 7.);
    let image = image::RgbaImage::from_fn(width, height, |x, y| {
        let a = sharp.get_pixel(x, y)[0] as f32 * 0.2;
        let b = soft.get_pixel(x, y)[0] as f32 / 3.;
        image::Rgba([0, 0, 0, (a + b * (1. - a / 255.)) as u8])
    });
    Some(Arc::new(gpui::RenderImage::new([image::Frame::new(image)])))
}

pub(super) fn shadow(time: String, em: f32) -> impl IntoElement {
    type Entry = (String, f32, Arc<gpui::RenderImage>);
    thread_local! {static LAST:RefCell<[Option<Entry>;2]>=const{RefCell::new([None,None])};}
    let width = (em * time.chars().count() as f32 + 2. * PAD).ceil();
    gpui::canvas(
        move |_, window, _| {
            LAST.with(|cache| {
                let slot = &mut cache.borrow_mut()[time.ends_with('°') as usize];
                if let Some((label, size, img)) = slot.as_ref() {
                    if *label == time && *size == em {
                        return Some(img.clone());
                    }
                }
                let img = mask(&time, em)?;
                if let Some((_, _, old)) = slot.replace((time, em, img.clone())) {
                    let _ = window.drop_image(old);
                }
                Some(img)
            })
        },
        |bounds, img, window, _| {
            if let Some(img) = img {
                let _ = window.paint_image(bounds, Default::default(), img, 0, false);
            }
        },
    )
    .absolute()
    .top(px(-PAD))
    .left(px(-PAD))
    .w(px(width))
    .h(px((em + 2. * PAD).ceil()))
}
