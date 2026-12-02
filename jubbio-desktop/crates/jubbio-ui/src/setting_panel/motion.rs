use std::time::{Duration, Instant};

/// Per-panel interaction state. Idle panels do not schedule animation frames.
pub struct PanelMotion {
    opened: Instant,
    title: Instant,
    bar: Option<Instant>,
    warning: Option<Instant>,
    copied: Option<Instant>,
}

impl Default for PanelMotion {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            opened: now,
            title: now,
            bar: None,
            warning: None,
            copied: None,
        }
    }
}

impl PanelMotion {
    pub fn tab_changed(&mut self) {
        self.title = Instant::now();
    }
    pub fn warn(&mut self) {
        self.warning = Some(Instant::now());
    }
    pub fn copied(&mut self) {
        self.copied = Some(Instant::now());
    }

    pub fn frame(&mut self, dirty: bool) -> PanelFrame {
        let now = Instant::now();
        if dirty {
            self.bar.get_or_insert(now);
        } else {
            self.bar = None;
        }
        let elapsed = |at: Instant| now.duration_since(at).as_secs_f32();
        let ease = |t: f32| 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(2);
        let title = (elapsed(self.title) / 0.8).clamp(0.0, 1.0);
        let bar = self.bar.map(|at| ease(elapsed(at) / 0.3)).unwrap_or(1.0);
        let warning = self.warning.map(elapsed).unwrap_or(1.0);
        let shake = if warning < 0.4 {
            const KEYS: [f32; 8] = [0.0, -8.0, 8.0, -6.0, 6.0, -3.0, 3.0, 0.0];
            let p = ease(warning / 0.4) * 7.0;
            let i = (p.floor() as usize).min(7);
            KEYS[i] + (KEYS[(i + 1).min(7)] - KEYS[i]) * p.fract()
        } else {
            0.0
        };
        let flash = if warning < 0.6 {
            let p = ease(warning / 0.6);
            if p < 0.1 {
                p / 0.1
            } else if p < 0.8 {
                1.0
            } else {
                (1.0 - p) / 0.2
            }
        } else {
            0.0
        };
        let copied = self
            .copied
            .is_some_and(|at| now.duration_since(at) < Duration::from_millis(1200));
        let fade = ease(elapsed(self.opened) / 0.3);
        PanelFrame {
            title,
            bar,
            shake,
            flash,
            copied,
            fade,
            animating: title < 1.0 || bar < 1.0 || warning < 0.6 || copied || fade < 1.0,
        }
    }
}

pub struct PanelFrame {
    pub title: f32,
    pub bar: f32,
    pub shake: f32,
    pub flash: f32,
    pub copied: bool,
    pub fade: f32,
    pub animating: bool,
}
