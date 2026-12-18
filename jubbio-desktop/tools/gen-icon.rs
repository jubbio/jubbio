// Rebuild desktop icons from assets/desktop-app-logo.png:
// cargo run --offline --example gen-icon
// cargo run --offline --example gen-icon -- --macos
// cargo run --offline --example gen-icon -- --appx
// Sizes must match the previous ICO (tray picks the largest, Windows scales).
// Corners are rounded at 25% radius with transparency; Windows does not mask icons.
use image::RgbaImage;

fn main() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = image::open(root.join("assets/desktop-app-logo.png")).expect("source PNG").into_rgba8();
    let source = square(&source);
    let format = std::env::args().nth(1);
    if format.as_deref() == Some("--appx") {
        let assets = root.join("packaging/windows/appx/Assets");
        // The shell looks up three separate resources even when the artwork is identical.
        // https://learn.microsoft.com/windows/apps/design/iconography/app-icon-construction
        for size in [16, 20, 24, 30, 32, 36, 40, 44, 48, 60, 64, 72, 80, 96, 256] {
            let png = encode_png(&icon_frame(&source, size));
            for suffix in ["", "_altform-unplated", "_altform-lightunplated"] {
                let name = format!("Square44x44Logo.targetsize-{size}{suffix}.png");
                std::fs::write(assets.join(name), &png).expect("write AppX icon");
            }
        }
        return;
    }
    if format.as_deref() == Some("--macos") {
        let output = root.join("packaging/macos/icon.icns");
        std::fs::write(&output, encode_icns(&source)).expect("write macOS icon");
        println!("wrote {}", output.display());
        return;
    }
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
    let mut images = Vec::new();
    for size in sizes {
        images.push((size, icon_frame(&source, size)));
        eprintln!("{} center alpha: {}", size, images.last().unwrap().1.get_pixel(size / 2, size / 2).0[3]);
    }

    // ICO container: BMP payloads for small sizes (CreateIconFromResourceEx and
    // old shell lists want DIB data), PNG for 256 (allowed since Vista).
    let mut directory = Vec::new();
    let mut payloads = Vec::new();
    for (size, frame) in &images {
        let encoded = if *size >= 256 { encode_png(frame) } else { encode_bmp(frame) };
        directory.push(ico_entry(*size, encoded.len() as u32, payloads.len() as u32));
        payloads.extend(encoded);
    }
    let mut file = Vec::<u8>::new();
    file.extend(0u16.to_le_bytes()); // reserved
    file.extend(1u16.to_le_bytes()); // icon type
    file.extend((sizes.len() as u16).to_le_bytes());
    file.extend(directory.iter().flatten());
    file.extend(&payloads);
    std::fs::write(root.join("assets/jubbio.ico"), &file).expect("write jubbio.ico");
    println!("wrote {} entries, {} bytes", sizes.len(), file.len());
}

fn icon_frame(source: &RgbaImage, size: u32) -> RgbaImage {
    let resized = image::imageops::resize(source, size, size, image::imageops::FilterType::Lanczos3);
    apply_mask(resized, size, size / 4)
}

fn encode_icns(source: &RgbaImage) -> Vec<u8> {
    // Standard and Retina representations from a macOS iconset, encoded as PNG chunks.
    let sizes = [
        (16, [b"icp4"].as_slice()),
        (32, [b"icp5", b"ic11"].as_slice()),
        (64, [b"ic12"].as_slice()),
        (128, [b"ic07"].as_slice()),
        (256, [b"ic08", b"ic13"].as_slice()),
        (512, [b"ic09", b"ic14"].as_slice()),
        (1024, [b"ic10"].as_slice()),
    ];
    let mut file = b"icns\0\0\0\0".to_vec();
    for (size, types) in sizes {
        let png = encode_png(&icon_frame(source, size));
        for kind in types {
            file.extend_from_slice(*kind);
            file.extend_from_slice(&((png.len() + 8) as u32).to_be_bytes());
            file.extend_from_slice(&png);
        }
    }
    let length = file.len() as u32;
    file[4..8].copy_from_slice(&length.to_be_bytes());
    file
}

fn square(image: &RgbaImage) -> RgbaImage {
    let side = image.width().min(image.height());
    let x = (image.width() - side) / 2;
    let y = (image.height() - side) / 2;
    image::imageops::crop_imm(image, x, y, side, side).to_image()
}

// Standard rounded-square SDF: distance < 0 inside, coverage is 0.5 - distance
// clamped, so edges land exactly on pixel centers.
fn rounded_mask(size: u32, radius: u32) -> Vec<f32> {
    let radius = radius as f32;
    let half = size as f32 / 2.0;
    (0..size * size)
        .map(|index| {
            let px = ((index % size) as f32 + 0.5 - half).abs();
            let py = ((index / size) as f32 + 0.5 - half).abs();
            let qx = (px - (half - radius)).max(0.0);
            let qy = (py - (half - radius)).max(0.0);
            let inner = (px - (half - radius)).max(py - (half - radius)).min(0.0);
            let distance = (qx * qx + qy * qy).sqrt() + inner - radius;
            (0.5 - distance).clamp(0.0, 1.0)
        })
        .collect()
}

fn apply_mask(mut image: RgbaImage, size: u32, radius: u32) -> RgbaImage {
    let mask = rounded_mask(size, radius);
    for (index, pixel) in image.pixels_mut().enumerate() {
        pixel.0[3] = (pixel.0[3] as f32 * mask[index]) as u8;
    }
    image
}

// BITMAPINFOHEADER + bottom-up BGRA rows + all-zero AND mask.
fn encode_bmp(frame: &RgbaImage) -> Vec<u8> {
    let size = frame.width() as usize;
    let row = size * 4;
    let and_row = ((size + 31) / 32) * 4;
    let mut bmp = Vec::with_capacity(40 + row * size + and_row * size);
    bmp.extend(40u32.to_le_bytes()); // biSize
    bmp.extend((size as i32).to_le_bytes());
    bmp.extend(((size as i32) * 2).to_le_bytes()); // XOR + AND heights
    bmp.extend(1u16.to_le_bytes()); // planes
    bmp.extend(32u16.to_le_bytes()); // bpp
    bmp.extend(0u32.to_le_bytes()); // BI_RGB
    // Win32's biSizeImage is a DWORD even on 64-bit hosts. Serializing usize here
    // writes 8 bytes and shifts every pixel by one BGRA pixel (the left-edge artifact).
    bmp.extend(((row * size + and_row * size) as u32).to_le_bytes()); // biSizeImage
    bmp.extend([0; 16]); // xppm, yppm, colors, important
    assert_eq!(bmp.len(), 40, "BITMAPINFOHEADER must end exactly where the pixel rows start");
    for y in (0..size).rev() {
        for x in 0..size {
            let pixel = frame.get_pixel(x as u32, y as u32).0;
            bmp.extend([pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }
    bmp.extend(std::iter::repeat(0).take(and_row * size));
    assert_eq!(bmp.len(), 40 + row * size + and_row * size, "unexpected ICO frame bytes");
    bmp
}

fn encode_png(frame: &RgbaImage) -> Vec<u8> {
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(frame.clone())
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .expect("encode png");
    png
}

fn ico_entry(size: u32, bytes: u32, offset: u32) -> Vec<u8> {
    let byte = |value: u32| if value >= 256 { 0 } else { value as u8 };
    let mut entry = Vec::with_capacity(16);
    entry.push(byte(size));
    entry.push(byte(size));
    entry.extend([0, 0]); // color count, reserved
    entry.extend(1u16.to_le_bytes()); // planes
    entry.extend(32u16.to_le_bytes()); // bpp
    entry.extend(bytes.to_le_bytes());
    entry.extend((6 + 16 * 7 + offset).to_le_bytes());
    entry
}
