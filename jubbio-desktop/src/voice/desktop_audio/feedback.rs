//! Detect digital feedback when a second client on this PC plays the share.
//! Only the screen-audio pump calls this. The microphone path never enters here.
//! Keep a 2 kHz reference for matching and apply one gain to both full-rate
//! channels. No capture lookahead, no allocations in the steady-state path.
const BLOCK: usize = 20; // 10 ms at 2 kHz
const WINDOW: usize = BLOCK * 4;
const MAX_LAG: usize = 3200; // 1.6 s
const HISTORY: usize = MAX_LAG + WINDOW;
const REDUCED: f32 = 0.45;

#[derive(Default)]
pub(crate) struct FeedbackGuard {
    history: Vec<f32>,
    used: usize,
    blocks: u8,
    lag: usize,
    hits: u8,
    hold: usize,
    attenuated: bool,
    release: usize,
}

impl FeedbackGuard {
    pub(crate) fn process(&mut self, stereo: &mut [i16]) {
        if stereo.len() != 960 {
            return;
        }
        if self.history.is_empty() {
            self.history = vec![0.; HISTORY];
        }
        // A single ring would split the correlation windows. Shift a bounded
        // 13 KB buffer once per block instead, keeping the inner loop contiguous.
        if self.used == HISTORY {
            self.history.copy_within(BLOCK.., 0);
            self.used -= BLOCK;
        }
        for samples in stereo.chunks_exact(48) {
            self.history[self.used] = samples.iter().map(|&s| i32::from(s)).sum::<i32>() as f32 / 48.;
            self.used += 1;
        }

        self.blocks = (self.blocks + 1) % 4;
        if self.blocks == 0 && self.hold == 0 && self.release == 0 {
            if let Some(lag) = self.return_delay() {
                self.hits = if lag.abs_diff(self.lag) <= 3 { self.hits + 1 } else { 1 };
                self.lag = lag;
                if self.hits >= 3 {
                    // Reduce loop gain for a round trip and a little jitter.
                    // Preserve stereo and keep music audible throughout.
                    self.hold = lag.div_ceil(BLOCK) + 6;
                    self.release = 20;
                    self.hits = 0;
                    self.used = 0;
                }
            } else {
                self.hits = 0;
            }
        }
        if self.hold > 0 {
            if self.attenuated {
                ramp(stereo, REDUCED, REDUCED);
            } else {
                ramp(stereo, 1., REDUCED);
            }
            self.attenuated = true;
            self.hold -= 1;
        } else if self.release > 0 {
            let gain = REDUCED + (1.0 - REDUCED) * (20 - self.release) as f32 / 20.;
            ramp(stereo, gain, gain + 0.05 * (1. - REDUCED));
            self.release -= 1;
            if self.release == 0 {
                self.attenuated = false;
                self.used = 0;
            }
        }
    }

    fn return_delay(&self) -> Option<usize> {
        let end = self.used;
        if end < WINDOW * 2 {
            return None;
        }
        let start = end - WINDOW;
        let current = &self.history[start..end];
        let energy = current.iter().map(|x| x * x).sum::<f32>();
        if energy < 80. * 80. * WINDOW as f32 {
            return None;
        }
        // Search for a delayed, rising copy. Compare against other possible
        // delays too: sustained tones and periodic music have many matches.
        let mut power = self.history[..WINDOW].iter().map(|x| x * x).sum::<f32>();
        let mut best = 0.;
        let mut other = 0f32;
        let mut lag = 0;
        for offset in 0..=start - WINDOW {
            if offset > 0 {
                let old = self.history[offset - 1];
                let new = self.history[offset + WINDOW - 1];
                power += new * new - old * old;
            }
            // A steady song loop is allowed, even if the match is exact.
            // Require increasing power, not merely repeated material.
            if power < energy * 0.12 || power >= energy * 0.985 {
                continue;
            }
            let prev = &self.history[offset..offset + WINDOW];
            let dot: f32 = current.iter().zip(prev).map(|(x, y)| x * y).sum();
            if dot <= 0. {
                continue;
            }
            let score = dot * dot / (energy * power);
            let delay = start - offset;
            if score > best || (score > 0.94 && score >= best - 0.015) {
                if delay.abs_diff(lag) > 12 {
                    other = other.max(best);
                }
                best = score;
                lag = delay;
            } else if delay.abs_diff(lag) > 12 {
                other = other.max(score);
            }
        }
        (best >= 0.68
            && (best - other > 0.035
                || (best > 0.88
                    && lag > 0
                    && energy > 1.08 * self.history[start - lag..end - lag].iter().map(|x| x * x).sum::<f32>())))
        .then_some(lag)
    }
}

fn ramp(stereo: &mut [i16], from: f32, to: f32) {
    for (i, pair) in stereo.chunks_exact_mut(2).enumerate() {
        let gain = from + (to - from) * (i + 1) as f32 / 480.;
        for sample in pair {
            *sample = (*sample as f32 * gain) as i16;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(seed: &mut u32) -> i16 {
        *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (*seed >> 20) as i16 - 2048
    }

    #[test]
    fn growing_delayed_playback_is_broken_and_audio_recovers() {
        for delay in [6usize, 17, 43, 121] {
            let mut guard = FeedbackGuard::default();
            let mut seed = 9;
            let mut previous = vec![vec![0i16; 960]; delay];
            let mut broke = false;
            let mut peak = 0;
            for block in 0..(delay * 10 + 300) {
                let echo = &mut previous[block % delay];
                let mut mix = vec![0i16; 960];
                for (frame, last) in mix.chunks_exact_mut(2).zip(echo.chunks_exact(2)) {
                    let dry = if block < delay { noise(&mut seed) } else { 0 };
                    let sample =
                        (f32::from(dry) + f32::from(last[0]) * 1.28 + f32::from(noise(&mut seed)) * 0.003) as i16;
                    frame.fill(sample);
                }
                guard.process(&mut mix);
                broke |= guard.hold > 0;
                for pair in mix.chunks_exact(2) {
                    assert_eq!(pair[0], pair[1]);
                    peak = peak.max(pair[0].unsigned_abs());
                }
                *echo = mix;
            }
            assert!(broke, "missed {delay} blocks");
            assert!(peak < 24000, "{delay}: peak {peak}");
            // Stop playback before asking for a clean path. Even quiet seed
            // noise keeps feeding a connected positive-gain loop.
            for _ in 0..220 {
                guard.process(&mut [0; 960]);
            }
            let mut clean = [800; 960];
            guard.process(&mut clean);
            assert!(clean == [800; 960]);
        }
    }

    #[test]
    fn a_beat_repeated_at_constant_level_is_not_feedback() {
        let mut guard = FeedbackGuard::default();
        let mut seed = 710;
        let mut beat = vec![[0i16; 960]; 47];
        for chunk in &mut beat {
            for sample in chunk {
                *sample = noise(&mut seed);
            }
        }
        for frame in beat.iter().cycle().take(400) {
            let mut pcm = *frame;
            guard.process(&mut pcm);
            assert!(pcm == *frame);
        }
    }

    #[test]
    fn independent_stereo_music_and_silence_are_unchanged() {
        let mut guard = FeedbackGuard::default();
        let mut seed = 123;
        for block in 0..600 {
            let mut pcm = [0; 960];
            for (n, pair) in pcm.chunks_exact_mut(2).enumerate() {
                let t = (480 * block + n) as f32 / 48000.;
                if block < 200 {
                    pair[0] = noise(&mut seed);
                    pair[1] = noise(&mut seed);
                } else if block < 500 {
                    pair[0] = ((std::f32::consts::TAU * 440. * t).sin() * 12000.) as i16;
                    pair[1] = ((std::f32::consts::TAU * 660. * t).sin() * 9000.) as i16;
                }
            }
            let original = pcm;
            guard.process(&mut pcm);
            assert!(pcm == original, "false positive at {block}");
        }
    }
}
