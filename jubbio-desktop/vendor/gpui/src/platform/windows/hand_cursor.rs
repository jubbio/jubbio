//! JUBBIO PATCH: Windows has no stock grab/grabbing cursors. Draw them once as anti-aliased 32-bit
//! cursors (white palm, dark outline, soft edges) at the system cursor size, like the browser's
//! `cursor: grab` / `grabbing`, instead of the old 1-bit monochrome masks.
use std::ffi::c_void;
use windows::{
    Win32::{
        Foundation::E_FAIL,
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject,
            HGDIOBJ,
        },
        UI::WindowsAndMessaging::{CreateIconIndirect, GetSystemMetrics, HCURSOR, ICONINFO, SM_CXCURSOR},
    },
    core::{Error, Result},
};

// Both drawn on a 32×32 grid. Every shape is stroked first and filled afterwards, so the outline
// traces only the outside of the union; the short lines then mark the gaps between the fingers.
const OPEN: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">
<g stroke="#111" stroke-width="2.1" stroke-linejoin="round" fill="#111">
  <rect x="9.6" y="6.2" width="3.6" height="13" rx="1.8"/>
  <rect x="13.2" y="4.4" width="3.6" height="14" rx="1.8"/>
  <rect x="16.8" y="5.4" width="3.6" height="13" rx="1.8"/>
  <rect x="20.4" y="8" width="3.4" height="11" rx="1.7"/>
  <rect x="4.6" y="13.2" width="3.6" height="9.6" rx="1.8" transform="rotate(-38 6.4 18)"/>
  <path d="M9.6 14 H23.8 V21 C23.8 25 21 27.4 17.6 27.4 H14.6 C11.6 27.4 10 25.8 8.6 23.6 L5.6 19.4 L9.6 17.6 Z"/>
</g>
<g fill="#fff">
  <rect x="9.6" y="6.2" width="3.6" height="13" rx="1.8"/>
  <rect x="13.2" y="4.4" width="3.6" height="14" rx="1.8"/>
  <rect x="16.8" y="5.4" width="3.6" height="13" rx="1.8"/>
  <rect x="20.4" y="8" width="3.4" height="11" rx="1.7"/>
  <rect x="4.6" y="13.2" width="3.6" height="9.6" rx="1.8" transform="rotate(-38 6.4 18)"/>
  <path d="M9.6 14 H23.8 V21 C23.8 25 21 27.4 17.6 27.4 H14.6 C11.6 27.4 10 25.8 8.6 23.6 L5.6 19.4 L9.6 17.6 Z"/>
</g>
<g stroke="#111" stroke-width="0.85" stroke-linecap="round">
  <path d="M13.2 12.5 V16.4 M16.8 12.5 V16.4 M20.4 13 V16.4"/>
</g>
</svg>"##;

const CLOSED: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">
<g stroke="#111" stroke-width="2.1" stroke-linejoin="round" fill="#111">
  <rect x="9.6" y="10.4" width="3.6" height="7" rx="1.8"/>
  <rect x="13.2" y="9.6" width="3.6" height="7.6" rx="1.8"/>
  <rect x="16.8" y="10" width="3.6" height="7.2" rx="1.8"/>
  <rect x="20.4" y="11.2" width="3.4" height="6.4" rx="1.7"/>
  <path d="M9.6 14 H23.8 V21 C23.8 25 21 27.4 17.6 27.4 H14.6 C11.6 27.4 10 25.8 8.8 23.8 L7.2 18.4 C6.8 16.6 8.4 15.6 9.6 16.6 Z"/>
</g>
<g fill="#fff">
  <rect x="9.6" y="10.4" width="3.6" height="7" rx="1.8"/>
  <rect x="13.2" y="9.6" width="3.6" height="7.6" rx="1.8"/>
  <rect x="16.8" y="10" width="3.6" height="7.2" rx="1.8"/>
  <rect x="20.4" y="11.2" width="3.4" height="6.4" rx="1.7"/>
  <path d="M9.6 14 H23.8 V21 C23.8 25 21 27.4 17.6 27.4 H14.6 C11.6 27.4 10 25.8 8.8 23.8 L7.2 18.4 C6.8 16.6 8.4 15.6 9.6 16.6 Z"/>
</g>
<g stroke="#111" stroke-width="0.85" stroke-linecap="round">
  <path d="M13.2 13.2 V16.2 M16.8 13.2 V16.2 M20.4 13.6 V16.2"/>
</g>
</svg>"##;

pub(super) fn create(closed: bool) -> Result<HCURSOR> {
    let fail = || Error::from_hresult(E_FAIL);
    // Sized like the stock cursors (SM_CXCURSOR, at least 32 px).
    let size = unsafe { GetSystemMetrics(SM_CXCURSOR) }.clamp(32, 256) as u32;
    let tree = usvg::Tree::from_str(if closed { CLOSED } else { OPEN }, &usvg::Options::default()).map_err(|_| fail())?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size).ok_or_else(fail)?;
    let scale = size as f32 / 32.0;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());

    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            biHeight: -(size as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    let color = unsafe { CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)? };
    if bits.is_null() {
        unsafe { let _ = DeleteObject(HGDIOBJ(color.0)); }
        return Err(fail());
    }
    // tiny-skia is premultiplied RGBA; an alpha cursor wants premultiplied BGRA.
    let target = unsafe { std::slice::from_raw_parts_mut(bits as *mut u8, (size * size * 4) as usize) };
    for (out, pixel) in target.chunks_exact_mut(4).zip(pixmap.data().chunks_exact(4)) {
        out[0] = pixel[2];
        out[1] = pixel[1];
        out[2] = pixel[0];
        out[3] = pixel[3];
    }
    // The 1-bit mask is unused for a 32-bit colour cursor but must exist.
    let stride = (size as usize).div_ceil(16) * 2;
    let mask_bits = vec![0u8; stride * size as usize];
    let mask = unsafe { CreateBitmap(size as i32, size as i32, 1, 1, Some(mask_bits.as_ptr().cast())) };
    // Both states share the palm hotspot, so taking hold doesn't shift the pointer.
    let hotspot = (16.0 * scale) as u32;
    let icon = ICONINFO {
        fIcon: false.into(),
        xHotspot: hotspot,
        yHotspot: hotspot,
        hbmMask: mask,
        hbmColor: color,
    };
    let cursor = unsafe { CreateIconIndirect(&icon) };
    unsafe {
        let _ = DeleteObject(HGDIOBJ(mask.0));
        let _ = DeleteObject(HGDIOBJ(color.0));
    }
    Ok(HCURSOR(cursor?.0))
}
