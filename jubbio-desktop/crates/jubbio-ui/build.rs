//! Embeds every file under `assets/` so `svg().path("icons/x.svg")` and `img("icons/x.svg")` resolve
//! without touching the disk at run time.
use std::{env, fmt::Write, fs, path::Path};

fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, root, out);
        } else if let Ok(relative) = path.strip_prefix(root) {
            out.push(relative.to_string_lossy().replace('\\', "/"));
        }
    }
}

fn square_rgba(path: &Path) -> (usize, Vec<u8>) {
    let reader = std::io::BufReader::new(fs::File::open(path).unwrap());
    let mut png = png::Decoder::new(reader).read_info().unwrap();
    let mut pixels = vec![0; png.output_buffer_size().unwrap()];
    let info = png.next_frame(&mut pixels).unwrap();
    assert_eq!((info.color_type, info.bit_depth), (png::ColorType::Rgba, png::BitDepth::Eight));
    assert_eq!(info.width, info.height);
    (info.width as usize, pixels)
}

// Menu icons occupy 20–28 logical pixels. Embed a high-DPI variant so GPUI
// never needs to keep 1280px textures for them. Average premultiplied colors
// over each source region to prevent halos along transparent edges.
fn pack_icon(path: &Path, output: &Path) {
    let (width, pixels) = square_rgba(path);
    let side = width.min(160);
    let mut small = Vec::with_capacity(side * side * 4);
    let region = |i: usize| i * width / side..(i + 1) * width / side;
    for y in 0..side {
        for x in 0..side {
            let mut rgb = [0u32; 3];
            let mut alpha = 0;
            let n = (region(x).len() * region(y).len()) as u32;
            for row in region(y) {
                for col in region(x) {
                    let p = &pixels[4 * (row * width + col)..];
                    let a = u32::from(p[3]);
                    alpha += a;
                    for c in 0..3 { rgb[c] += u32::from(p[c]) * a; }
                }
            }
            small.extend(rgb.map(|c| ((c + alpha / 2) / alpha.max(1)) as u8));
            small.push(((alpha + n / 2) / n) as u8);
        }
    }
    let mut encoder = png::Encoder::new(fs::File::create(output).unwrap(), side as u32, side as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header().unwrap().write_image_data(&small).unwrap();
}

// Independently decodable cells keep the 4092x4092 RGBA sheet out of the
// running application's heap. The offset table has a sentinel for the last cell.
fn pack_sheet(path: &Path, output: &Path) {
    const GRID: usize = 62;
    let (width, pixels) = square_rgba(path);
    assert_eq!(width % GRID, 0);
    let stride = width / GRID;
    let mut cells = vec![0; (GRID * GRID + 1) * 4];
    let mut cell = Vec::with_capacity(stride * stride * 4);
    for index in 0..GRID * GRID {
        let offset = u32::try_from(cells.len()).unwrap();
        cells[index * 4..][..4].copy_from_slice(&offset.to_le_bytes());
        cell.clear();
        for row in 0..stride {
            let start = ((index / GRID * stride + row) * width + index % GRID * stride) * 4;
            cell.extend_from_slice(&pixels[start..start + stride * 4]);
        }
        let mut encoder = png::Encoder::new(&mut cells, stride as u32, stride as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_compression(png::Compression::Fast);
        encoder.write_header().unwrap().write_image_data(&cell).unwrap();
    }
    let end = u32::try_from(cells.len()).unwrap();
    cells[GRID * GRID * 4..][..4].copy_from_slice(&end.to_le_bytes());
    fs::write(output, cells).unwrap();
}

fn main() {
    let manifest = env::var("CARGO_MANIFEST_DIR").unwrap();
    let root = Path::new(&manifest).join("../../assets");
    let mut files = Vec::new();
    walk(&root, &root, &mut files);
    let mut code = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    for file in &files {
        // A removal need not change the newest file mtime in the directory.
        // Track individual inputs so a moved sound cannot leave a stale include_bytes! entry.
        println!("cargo:rerun-if-changed=../../assets/{file}");
        if matches!(file.as_str(), "icons/nexus.png" | "presence/online.png" | "presence/offline.png" | "presence/dnd.png" | "presence/idle.png") {
            let name = file.replace(".png", "-small.png");
            let output = Path::new(&env::var("OUT_DIR").unwrap()).join(name.replace('/', "-"));
            pack_icon(&root.join(file), &output);
            writeln!(code, "    ({name:?}, include_bytes!({output:?})),").unwrap();
        }
        if matches!(file.as_str(), "twemoji-sheet-32.png" | "twemoji-sheet-64.png") {
            let name = file.replace(".png", ".cells");
            let output = Path::new(&env::var("OUT_DIR").unwrap()).join(&name);
            pack_sheet(&root.join(file), &output);
            writeln!(code, "    ({name:?}, include_bytes!({output:?})),").unwrap();
            continue;
        }
        let absolute = root.join(file).to_string_lossy().replace('\\', "/");
        writeln!(code, "    ({file:?}, include_bytes!({absolute:?})),").unwrap();
    }
    code.push_str("];\n");
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("assets.rs");
    fs::write(out, code).unwrap();
    println!("cargo:rerun-if-changed=../../assets");
}
