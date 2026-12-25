//! Level-based microphone gate matching Electron's voiceActivityGate.ts.
pub(crate) struct VoiceActivityGate {
    hold: usize,
    gain: f32,
    headroom: f32,
    automatic_gain: f32,
}

impl VoiceActivityGate {
    pub(crate) fn new() -> Self {
        Self { hold: 0, gain: 1.0, headroom: 1.0, automatic_gain: 1.0 }
    }

    /// Use the already captured 10 ms block for peak detection. No additional
    /// frames, allocations or locks on the device callback. Manual attenuation
    /// and unity gain retain the original mapping, including immediate mute.
    pub(crate) fn apply_input_gain(&mut self, samples: &mut [i16], percent: u32) {
        if percent <= 100 {
            self.headroom = 1.0;
            if percent != 100 {
                for sample in samples {
                    *sample = (i32::from(*sample) * percent as i32 / 100) as i16;
                }
            }
            return;
        }
        let requested = percent.min(200) as f32 / 100.0;
        for frame in samples.chunks_mut(480) {
            // Ramp into loud syllables over up to 2 ms. Recover gradually
            // (120 ms time constant) so a sustained vowel keeps its shape.
            let mut envelope = [1.0_f32; 480];
            let mut limit = 1.0_f32;
            for (i, sample) in frame.iter().enumerate().rev() {
                let peak = f32::from(sample.unsigned_abs()) * requested;
                limit = (limit + 0.5 / 96.0).min(1.0);
                if peak > 31_000.0 {
                    limit = limit.min(31_000.0 / peak);
                }
                envelope[i] = limit;
            }
            for (sample, ceiling) in frame.iter_mut().zip(envelope) {
                self.headroom = (self.headroom + (1.0 - self.headroom) / 5760.0).min(ceiling);
                *sample = (f32::from(*sample) * requested * self.headroom).round() as i16;
            }
        }
    }

    // Native ADM disables hardware AGC. Level only audible blocks after the
    // gate, without changing the user's device volume or the gate threshold.
    pub(crate) fn auto_level(&mut self, samples: &mut [i16], enabled: bool) {
        if !enabled {
            self.automatic_gain = 1.0;
            return;
        }
        let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0) as f32;
        if peak < 256.0 {
            return;
        }
        // Aim for -6 dBFS peak. Recover slowly between syllables and limit
        // sudden peaks immediately. Bound compensation to +/- 6 dB.
        let target = (16384.0 / peak).clamp(0.5, 2.0);
        let rate = if target < self.automatic_gain { 0.2 } else { 0.01 };
        self.automatic_gain += rate * (target - self.automatic_gain);
        self.automatic_gain = self.automatic_gain.min(31000.0 / peak);
        for sample in samples {
            *sample = (f32::from(*sample) * self.automatic_gain).round() as i16;
        }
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
            // Reopen in time for short initial consonants after a pause.
            let smoothing = (-1.0f32 / (48_000.0 * if target > 0.0 { 0.0015 } else { 0.04 })).exp();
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
    fn automatic_level_respects_silence_limits_peaks_and_can_be_disabled() {
        let mut gate = VoiceActivityGate::new();
        for _ in 0..100 { gate.auto_level(&mut [4000; 480], true); }
        let mut quiet = [4000; 480];
        gate.auto_level(&mut quiet, true);
        assert!(quiet[0] > 6000);
        let mut silence = [0; 480];
        gate.auto_level(&mut silence, true);
        assert_eq!(silence, [0; 480]);
        let mut loud = [i16::MIN; 480];
        gate.auto_level(&mut loud, true);
        assert!(loud[0] >= -31000);
        let mut manual = [4000; 480];
        gate.auto_level(&mut manual, false);
        assert_eq!(manual, [4000; 480]);
    }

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
        assert!(speech[0] < 20 && speech[239] > 960 && speech[479] > 990);
    }

    #[test]
    fn manual_boost_preserves_transients_without_hard_clipping() {
        for _ in 0..100 {
            let mut gate = VoiceActivityGate::new();
            gate.apply_input_gain(&mut [], 200);
            let mut block = [1000; 480];
            block[240..244].copy_from_slice(&[20000, 26000, 30000, i16::MIN]);
            gate.apply_input_gain(&mut block, 200);
            assert_eq!(block[0], 2000);
            assert!(block[240] < block[241] && block[241] < block[242]);
            assert!(block.iter().all(|x| x.unsigned_abs() <= 31000));
            assert!(block[479] < 1100);
            for _ in 0..60 {
                block.fill(1000);
                gate.apply_input_gain(&mut block, 200);
            }
            assert!(block[479] > 1980);
            gate.apply_input_gain(&mut block, 0);
            assert_eq!(block, [0; 480]);
            let mut unity = [i16::MIN, -7, 0, 7, i16::MAX];
            gate.apply_input_gain(&mut unity, 100);
            assert_eq!(unity, [i16::MIN, -7, 0, 7, i16::MAX]);
            gate.apply_input_gain(&mut unity, 50);
            assert_eq!(unity, [-16384, -3, 0, 3, 16383]);
        }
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
