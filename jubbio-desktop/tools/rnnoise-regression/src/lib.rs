#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    const FRAME: usize = 480;
    const RATE: usize = 48_000;

    // Deterministic 16-bit fan noise: low-pass broadband noise and a motor hum.
    fn noise(seconds: usize, amplitude: f32, varying: bool) -> Vec<f32> {
        let mut rng = 17u32;
        let mut low_pass = 0.0;
        (0..seconds * RATE)
            .map(|i| {
                rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
                let white = rng as i32 as f32 / i32::MAX as f32;
                low_pass = 0.9 * low_pass + 0.1 * white;
                let t = i as f32 / RATE as f32;
                let envelope = if varying {
                    0.6 + 0.4 * (t * 0.7 * TAU).sin()
                } else {
                    1.0
                };
                (amplitude * envelope * (low_pass + 0.1 * (t * 120.0 * TAU).sin())).round()
            })
            .collect()
    }

    fn compare(input: &[f32]) -> (Vec<f32>, Vec<f32>) {
        let mut baseline = baseline::DenoiseState::new();
        let mut fixed = fixed::DenoiseState::new();
        let mut before = Vec::new();
        let mut after = Vec::new();
        for frame in input.chunks_exact(FRAME) {
            let mut output = [0.0; FRAME];
            baseline.process_frame(&mut output, frame);
            before.extend_from_slice(&output);
            fixed.process_frame(&mut output, frame);
            assert!(output.iter().all(|x| x.is_finite()));
            after.extend_from_slice(&output);
        }
        assert_eq!(before.len(), after.len());
        (before, after)
    }

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32).sqrt()
    }

    fn metrics(samples: &[f32]) -> (f32, f32, f32) {
        // Skip one second of model startup, equally for both implementations.
        let frames: Vec<_> = samples.chunks_exact(FRAME).skip(100).map(rms).collect();
        let jitter = (frames.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>() / (frames.len() - 1) as f32).sqrt();
        (
            rms(&samples[RATE..]),
            frames.iter().copied().fold(0.0, f32::max),
            jitter,
        )
    }

    #[test]
    fn steady_noise_has_less_frame_to_frame_pumping() {
        for amplitude in [100.0, 500.0, 2000.0] {
            let (before, after) = compare(&noise(10, amplitude, false));
            let a = metrics(&before);
            let b = metrics(&after);
            println!("steady {amplitude}: RMS/peak/jitter {a:?} -> {b:?}");
            assert!(b.0 < a.0, "residual noise must not increase");
            assert!(b.1 <= a.1, "noise bursts must not grow");
            assert!(b.2 < a.2, "frame-to-frame pumping must decrease");
        }
    }

    #[test]
    fn changing_noise_is_smoother_without_more_residual_noise() {
        let (before, after) = compare(&noise(10, 500.0, true));
        let a = metrics(&before);
        let b = metrics(&after);
        println!("varying: RMS/peak/jitter {a:?} -> {b:?}");
        assert!(b.0 < a.0 && b.1 < a.1);
        assert!(b.2 < a.2 * 0.9, "require at least 10% less pumping on this fixture");
    }

    #[test]
    fn silence_threshold_does_not_bypass_suppression() {
        let (before, after) = compare(&noise(10, 0.8, false));
        assert!(metrics(&before).1 > 0.0, "fixture must reproduce upstream leakage");
        assert_eq!(metrics(&after).1, 0.0);
    }

    #[test]
    fn silence_and_repeated_stream_initialization_are_stable() {
        for _ in 0..8 {
            let (_, silence) = compare(&vec![0.0; RATE * 2]);
            assert!(silence.iter().all(|&x| x == 0.0));
            let input = noise(2, 500.0, true);
            let (_, first) = compare(&input);
            let (_, second) = compare(&input);
            assert_eq!(first, second, "new streams must not inherit previous DSP state");
        }
    }

    fn speech_fixture() -> Vec<f32> {
        let path = std::env::var("RNNOISE_SPEECH_WAV").expect("set RNNOISE_SPEECH_WAV to a 48 kHz mono 16-bit PCM WAV");
        let wav = std::fs::read(path).unwrap();
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        let mut format_ok = false;
        let mut speech = None;
        let mut pos = 12;
        while pos + 8 <= wav.len() {
            let size = u32::from_le_bytes(wav[pos + 4..pos + 8].try_into().unwrap()) as usize;
            let data = &wav[pos + 8..pos + 8 + size];
            match &wav[pos..pos + 4] {
                b"fmt " => {
                    assert_eq!(u16::from_le_bytes(data[..2].try_into().unwrap()), 1);
                    assert_eq!(u16::from_le_bytes(data[2..4].try_into().unwrap()), 1);
                    assert_eq!(u32::from_le_bytes(data[4..8].try_into().unwrap()), RATE as u32);
                    assert_eq!(u16::from_le_bytes(data[14..16].try_into().unwrap()), 16);
                    format_ok = true;
                }
                b"data" => {
                    speech = Some(
                        data.chunks_exact(2)
                            .map(|x| i16::from_le_bytes([x[0], x[1]]) as f32)
                            .collect(),
                    )
                }
                _ => {}
            }
            pos += 8 + size + size % 2;
        }
        assert!(format_ok);
        speech.expect("missing WAV data")
    }

    #[test]
    #[ignore = "requires speech fixture; run run-windows.ps1 or set RNNOISE_SPEECH_WAV"]
    fn normal_and_quiet_speech_survive_with_background_noise() {
        let speech = speech_fixture();
        for volume in [1.0, 0.2] {
            let mut input = noise(speech.len() / RATE + 5, 500.0, false);
            for (i, &sample) in speech.iter().enumerate() {
                input[i + RATE] = (input[i + RATE] + volume * sample).round();
            }
            let (before, after) = compare(&input);
            let mut before_energy = 0.0;
            let mut after_energy = 0.0;
            let mut onset_before = 0.0;
            let mut onset_after = 0.0;
            let mut previous_active = false;
            let mut frames = 0;
            for (i, frame) in speech.chunks_exact(FRAME).enumerate() {
                let active = rms(frame) * volume > 100.0;
                if active {
                    // RNNoise's overlap-add output is delayed by one frame.
                    let offset = RATE + (i + 1) * FRAME;
                    let a = rms(&before[offset..offset + FRAME]).powi(2);
                    let b = rms(&after[offset..offset + FRAME]).powi(2);
                    before_energy += a;
                    after_energy += b;
                    if !previous_active {
                        onset_before += a;
                        onset_after += b;
                    }
                    frames += 1;
                }
                previous_active = active;
            }
            assert!(frames > 100, "fixture must contain enough audible speech");
            let gain_db = 10.0 * (after_energy / before_energy).log10();
            let onset_db = 10.0 * (onset_after / onset_before).log10();
            println!("speech volume={volume}: {frames} frames, gain={gain_db:.3} dB, word onset={onset_db:.3} dB");
            assert!(gain_db > -1.0, "speech energy must stay within 1 dB of upstream");
            assert!(onset_db > -1.0, "word onsets must stay within 1 dB of upstream");
        }
    }
}
#[cfg(test)]
#[path = "../../../vendor/webrtc-sys/src/voice_activity_gate.rs"]
mod voice_activity_gate;
