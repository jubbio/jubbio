//! Static content for the auth screens:
//! - legal text (the same JSON the web app renders in the register dialog)
//! - the background doodle grid from `AuthLayout.tsx` (DoodlePattern)

use serde_json::Value;

const TERMS: &str = include_str!(concat!(env!("JUBBIO_SHARED_SRC"), "/data/legal/terms-of-service.json"));
const PRIVACY: &str = include_str!(concat!(env!("JUBBIO_SHARED_SRC"), "/data/legal/privacy-policy.json"));

/// (title, body) for the legal dialog; body is the flattened section text.
pub fn legal(which: i32) -> (String, String) {
    let raw = if which == 0 { TERMS } else { PRIVACY };
    let v: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
    let title = v.get("title").and_then(Value::as_str).unwrap_or_default().to_string();
    let mut out = String::new();
    if let Some(sections) = v.get("sections").and_then(Value::as_array) {
        for section in sections {
            if let Some(t) = section.get("title").and_then(Value::as_str) {
                out.push_str(t);
                out.push_str("\n\n");
            }
            if let Some(items) = section.get("content").and_then(Value::as_array) {
                flatten(items, &mut out);
            }
            out.push('\n');
        }
    }
    (title, out.trim_end().to_string())
}

fn flatten(items: &[Value], out: &mut String) {
    for item in items {
        if let Some(t) = item.get("title").and_then(Value::as_str) {
            out.push_str(t);
            out.push('\n');
        }
        if let Some(t) = item.get("text").and_then(Value::as_str) {
            out.push_str(t);
            out.push('\n');
        }
        if let Some(list) = item.get("items").and_then(Value::as_array) {
            for entry in list {
                match entry {
                    Value::String(s) => out.push_str(&format!("• {s}\n")),
                    Value::Object(o) => {
                        let label = o.get("label").or_else(|| o.get("title")).and_then(Value::as_str).unwrap_or_default();
                        let value = o.get("value").or_else(|| o.get("text")).and_then(Value::as_str).unwrap_or_default();
                        if label.is_empty() {
                            out.push_str(&format!("• {value}\n"));
                        } else {
                            out.push_str(&format!("• {label}: {value}\n"));
                        }
                    }
                    _ => {}
                }
            }
        }
        if let Some(note) = item.get("note").and_then(Value::as_str) {
            out.push_str(note);
            out.push('\n');
        }
        if let Some(children) = item.get("content").and_then(Value::as_array) {
            flatten(children, out);
        }
        out.push('\n');
    }
}

/// One background icon: x/y in percent of the window, rotation in degrees, icon index.
#[derive(Debug, Clone, Copy)]
pub struct DoodleSpot {
    pub xp: f32,
    pub yp: f32,
    pub rot: f32,
    pub idx: i32,
}

/// Port of DoodlePattern: 32 columns × 22 rows, odd rows shifted half a cell,
/// icons cycle through the 32 lucide glyphs, rotation = ((row + col) * 30) % 360.
pub fn doodles() -> Vec<DoodleSpot> {
    const COLS: i32 = 32;
    const ROWS: i32 = 22;
    let cell_w = 100.0_f32 / (COLS - 2) as f32;
    let cell_h = 100.0_f32 / (ROWS - 2) as f32;
    let mut out = Vec::with_capacity((COLS * ROWS) as usize);
    let mut icon = 0;
    for row in 0..ROWS {
        for col in 0..COLS {
            let offset = row % 2 == 1;
            let adjusted = if offset { col as f32 - 0.5 } else { col as f32 };
            out.push(DoodleSpot {
                xp: (adjusted - 1.0) * cell_w,
                yp: (row - 1) as f32 * cell_h,
                rot: (((row + col) * 30) % 360) as f32,
                idx: icon % 32,
            });
            icon += 1;
        }
    }
    out
}
