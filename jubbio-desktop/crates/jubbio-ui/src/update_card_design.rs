//! Update card dimensions and progress math shared with the lightweight Windows renderer.
pub const WIDTH: f32 = 360.0;
pub const RADIUS: f32 = 14.0;
pub const PAD_X: f32 = 28.0;
pub const PAD_TOP: f32 = 38.0;
pub const PAD_BOTTOM: f32 = 40.0;
pub const LOGO_SIZE: f32 = 46.0;
pub const TITLE_GAP: f32 = 26.0;
pub const TITLE_SIZE: f32 = 15.0;
pub const TITLE_LINE: f32 = 21.0;
pub const VERSION_GAP: f32 = 6.0;
pub const VERSION_SIZE: f32 = 12.0;
pub const VERSION_LINE: f32 = 17.0;
pub const ROW_GAP: f32 = 20.0;
pub const DETAIL_SIZE: f32 = 13.0;
pub const DETAIL_LINE: f32 = 18.0;
pub const BORDER_OPACITY: f32 = 0.09;
pub const SEGMENTS: usize = 32;
pub const SEGMENT_W: f32 = 6.0;
pub const SEGMENT_H: f32 = 7.0;
pub const SEGMENT_GAP: f32 = 2.0;
pub const SWEEP_SECONDS: f32 = 1.6;
pub const PROGRESS_BLUE: u32 = 0x60a5fa;

pub fn segment_opacity(index: usize, segments: usize, progress: Option<f32>, phase: f32) -> f32 {
    const DIM: f32 = 0.13;
    if let Some(fraction) = progress {
        let filled = (fraction.clamp(0.0, 1.0) * segments as f32).floor() as usize;
        return if index < filled { 1.0 } else { DIM };
    }

    const REACH: f32 = 4.0;
    let centre = -REACH + phase * (segments as f32 + REACH * 2.0);
    let glow = (1.0 - (index as f32 - centre).abs() / REACH).max(0.0);
    DIM + (1.0 - DIM) * glow * glow
}
