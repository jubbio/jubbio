//! Level-based microphone gate matching Electron's voiceActivityGate.ts.
pub(crate) struct VoiceActivityGate {
    hold: usize,
    gain: f32,
}

impl VoiceActivityGate {
    pub(crate) fn new() -> Self {
        Self { hold: 0, gain: 1.0 }
    }

    pub(crate) fn process(&mut self, samples: &mut [i16], enabled: bool, threshold: f32) {
        // Chromium runs this per 128-sample render quantum, not per RNNoise frame.
        for block in samples.chunks_mut(128) {
            let energy = block.iter().map(|&x| (f32::from(x) / 32768.0).powi(2)).sum::<f32>();
            let db = 10.0 * (energy / block.len() as f32).max(1e-10).log10();
            let threshold = if threshold.is_finite() {
                threshold.clamp(-100.0, 0.0)
            } else {
                -45.0
            };
            if !enabled || db >= threshold - if self.hold > 0 { 3.0 } else { 0.0 } {
                self.hold = 9_600;
            } else {
                self.hold = self.hold.saturating_sub(block.len());
            }
            let target = if !enabled || self.hold > 0 { 1.0 } else { 0.0 };
            let smoothing = (-1.0f32 / (48_000.0 * if target > 0.0 { 0.005 } else { 0.04 })).exp();
            for sample in block {
                self.gain = target + (self.gain - target) * smoothing;
                *sample = (f32::from(*sample) * self.gain) as i16;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hold_hysteresis_and_smooth_closure() {
        let mut gate = VoiceActivityGate::new();
        gate.process(&mut [1000; 480], true, -45.0);
        for _ in 0..30 {
            let mut block = [150; 480];
            gate.process(&mut block, true, -45.0);
            assert!(block[479] >= 149);
        }
        for _ in 0..18 {
            let mut block = [50; 480];
            gate.process(&mut block, true, -45.0);
            assert!(block[479] >= 49);
        }
        for _ in 0..40 {
            gate.process(&mut [50; 480], true, -45.0);
        }
        let mut quiet = [50; 480];
        gate.process(&mut quiet, true, -45.0);
        assert_eq!(quiet[479], 0);
        let mut speech = [1000; 480];
        gate.process(&mut speech, true, -45.0);
        assert!(speech[0] < 20 && speech[479] > 850);
    }
    #[test]
    fn disabled_gate_passes_audio_and_reopens() {
        let mut gate = VoiceActivityGate::new();
        let mut input = [42; 480];
        gate.process(&mut input, false, -45.0);
        assert_eq!(input, [42; 480]);
        for _ in 0..100 {
            gate.process(&mut [42; 480], true, -45.0);
        }
        for _ in 0..10 {
            gate.process(&mut [42; 480], false, -45.0);
        }
        let mut input = [1000; 480];
        gate.process(&mut input, false, -45.0);
        assert!(input[479] >= 999);
    }
    #[test]
    fn repeated_create_process_drop_and_partial_initialization() {
        for _ in 0..100 {
            drop(VoiceActivityGate::new());
            let mut gate = VoiceActivityGate::new();
            gate.process(&mut [], true, f32::NAN);
            gate.process(&mut [0; 480], true, -45.0);
            gate.process(&mut [1000; 480], false, -45.0);
            drop(gate);
        }
    }
}
