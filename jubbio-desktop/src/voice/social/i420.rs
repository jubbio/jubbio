//! WebCodecs requires tightly packed planes. Do not copy WebRTC stride padding.
pub(super) fn size(width: u32, height: u32) -> Option<usize> {
    if width == 0 || height == 0 || width > 7680 || height > 4320 || width % 2 != 0 || height % 2 != 0 {
        return None;
    }
    Some((width * height * 3 / 2) as usize)
}

pub(super) fn pack_into(width: u32, height: u32, planes: [(&[u8], u32); 3], dest: &mut [u8]) -> Option<()> {
    if dest.len() != size(width, height)? {
        return None;
    }
    let mut rest = dest;
    for (index, (plane, stride)) in planes.into_iter().enumerate() {
        let scale = if index == 0 { 1 } else { 2 };
        let (w, h, s) = ((width / scale) as usize, (height / scale) as usize, stride as usize);
        if s < w || plane.len() < s.checked_mul(h)? {
            return None;
        }
        let (out, next) = rest.split_at_mut(w * h);
        if s == w {
            out.copy_from_slice(&plane[..w * h]);
        } else {
            for (target, row) in out.chunks_exact_mut(w).zip(plane.chunks_exact(s)) {
                target.copy_from_slice(&row[..w]);
            }
        }
        rest = next;
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_planes_and_sizes() {
        assert_eq!(size(3840, 2160), Some(12_441_600));
        let p = [(&[0u8; 4][..], 2), (&[1u8][..], 1), (&[2u8][..], 1)];
        assert!(pack_into(2, 2, p, &mut [0; 5]).is_none());
        assert!(pack_into(2, 2, p, &mut [0; 7]).is_none());
        assert!(pack_into(0, 2, p, &mut []).is_none());
        assert!(size(u32::MAX, u32::MAX).is_none());
    }
}

// Only scale the private WebKit projection. The original frame remains
// untouched for the encoder, a full-size preview and the classic viewer.
#[cfg(any(unix, test))]
pub(super) fn scale_for(w: u32, h: u32, needed_width: u32) -> usize {
    if needed_width == 0 {
        return 1;
    }
    [8, 6, 4, 3, 2]
        .into_iter()
        .find(|&f| w % (2 * f) == 0 && h % (2 * f) == 0 && w / f >= needed_width.max(480))
        .unwrap_or(1) as usize
}

#[cfg(any(unix, test))]
pub(super) fn projection_packet(
    w: u32,
    h: u32,
    seq: u32,
    hd: bool,
    needed_width: u32,
    planes: [(&[u8], u32); 3],
) -> Option<Vec<u8>> {
    if size(w, h)? > 3840 * 2160 * 3 / 2 {
        return None;
    }
    let factor = scale_for(w, h, needed_width);
    let (dw, dh) = (w / factor as u32, h / factor as u32);
    let mut bytes = vec![0u8; 16 + size(dw, dh)?];
    for (dst, field) in bytes[..16].chunks_exact_mut(4).zip([seq, dw, dh, u32::from(hd)]) {
        dst.copy_from_slice(&field.to_le_bytes());
    }
    if factor == 1 {
        pack_into(w, h, planes, &mut bytes[16..])?;
    } else {
        let mut dest = &mut bytes[16..];
        for (i, (plane, pitch)) in planes.into_iter().enumerate() {
            let sub = if i == 0 { 1 } else { 2 };
            let (width, height, stride) = ((w / sub) as usize, (h / sub) as usize, pitch as usize);
            if stride < width || plane.len() < stride.checked_mul(height)? {
                return None;
            }
            let (out, rest) = dest.split_at_mut(width * height / (factor * factor));
            match factor {
                2 => box_scale::<2>(plane, stride, width, out),
                3 => box_scale::<3>(plane, stride, width, out),
                4 => box_scale::<4>(plane, stride, width, out),
                6 => box_scale::<6>(plane, stride, width, out),
                8 => box_scale::<8>(plane, stride, width, out),
                _ => return None,
            }
            dest = rest;
        }
    }
    Some(bytes)
}

// Integer area filtering avoids aliasing fine text and touches each source
// byte once. No temporary RGB frame and no padding bytes cross the bridge.
#[cfg(any(unix, test))]
fn box_scale<const N: usize>(data: &[u8], stride: usize, width: usize, dest: &mut [u8]) {
    let area = (N * N) as u16;
    let mut row_sum = vec![0u16; width];
    for (row, band) in dest.chunks_exact_mut(width / N).zip(data.chunks_exact(stride * N)) {
        row_sum.fill(0);
        for line in band.chunks_exact(stride) {
            for (sum, &pixel) in row_sum.iter_mut().zip(&line[..width]) {
                *sum += pixel as u16;
            }
        }
        for (target, block) in row.iter_mut().zip(row_sum.chunks_exact(N)) {
            *target = ((block.iter().sum::<u16>() + area / 2) / area) as u8;
        }
    }
}

#[cfg(test)]
#[test]
fn projection_fits_visible_pixels_and_preserves_fullscreen_detail() {
    for (w, h) in [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)] {
        assert_eq!(scale_for(w, h, w), 1);
        assert_eq!(scale_for(w, h, 0), 1);
        assert_eq!(w / scale_for(w, h, 640) as u32, 640);
        assert!(w / scale_for(w, h, 900) as u32 >= 900);
    }
    let luma: Vec<u8> = (0..4)
        .flat_map(|_| (0..960usize).map(|i| ((i % 2) * 20) as u8).chain([255, 255]))
        .collect();
    let u = vec![44u8; 480 * 2];
    let v = vec![177u8; 480 * 2];
    let p = projection_packet(960, 4, 17, true, 480, [(&luma, 962), (&u, 480), (&v, 480)]).unwrap();
    assert_eq!(p.len(), 16 + 480 * 3);
    assert_eq!(&p[..16], &[17, 0, 0, 0, 224, 1, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0]);
    assert!(p[16..976].iter().all(|&x| x == 10));
    assert!(p[976..1216].iter().all(|&x| x == 44));
    assert!(p[1216..].iter().all(|&x| x == 177));
}
