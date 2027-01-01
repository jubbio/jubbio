//! Short-lived, process-local meter for the native microphone already open in a call.
//! The audio callback never wakes the UI, takes a lock, or retains PCM. With no
//! visible meter the only work is one relaxed flag check per capture block.
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

static READERS: AtomicUsize = AtomicUsize::new(0);
static LATEST: AtomicU64 = AtomicU64::new(0);

/// One 10 ms block, before suppression and after the gate and gain controls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Levels {
    pub input_db: f32,
    pub output_db: f32,
    pub clipping: bool,
}

pub struct Meter {
    last: u64,
}

impl Meter {
    pub fn listen() -> Self {
        READERS.fetch_add(1, Relaxed);
        Self {
            last: LATEST.load(Relaxed),
        }
    }

    /// No value until a fresh block arrives. In particular, opening the panel
    /// in a new room cannot show the final level of an earlier call.
    pub fn read(&mut self) -> Option<Levels> {
        let block = LATEST.load(Relaxed);
        if block == self.last {
            return None;
        }
        self.last = block;
        let db = |rms: u16| {
            let value = f32::from(rms & 0x7fff) / 32768.;
            (20. * value.log10()).clamp(-100., 0.)
        };
        Some(Levels {
            input_db: db((block >> 16) as u16),
            output_db: db(block as u16),
            clipping: block & 0x8000_8000 != 0,
        })
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        if READERS.fetch_sub(1, Relaxed) == 1 {
            LATEST.store(0, Relaxed);
        }
    }
}

// RMS occupies 15 bits. The high bit carries a peak overload indication.
fn rms(pcm: &[i16]) -> u16 {
    let mut energy = 0u64;
    let mut clipped = false;
    for &sample in pcm {
        let value = i32::from(sample);
        energy += (value * value) as u64;
        clipped |= value.abs() >= 32440;
    }
    let mean = energy as f64 / pcm.len().max(1) as f64;
    (mean.sqrt().round() as u16).min(0x7fff) | (u16::from(clipped) << 15)
}

pub(crate) fn before(pcm: &[i16]) -> Option<u16> {
    (READERS.load(Relaxed) > 0).then(|| rms(pcm))
}

pub(crate) fn after(input: u16, pcm: &[i16]) {
    let generation = (LATEST.load(Relaxed) >> 32).wrapping_add(1);
    LATEST.store(
        (generation << 32) | (u64::from(input) << 16) | u64::from(rms(pcm)),
        Relaxed,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_only_new_frames_and_no_replay_across_calls() {
        let source = [16384_i16; 480];
        assert!(before(&source).is_none());
        let mut reader = Meter::listen();
        assert!(reader.read().is_none());
        after(before(&source).unwrap(), &[8192; 480]);
        let frame = reader.read().unwrap();
        assert!((frame.input_db + 6.02).abs() < 0.01);
        assert!((frame.output_db + 12.04).abs() < 0.01);
        assert!(!frame.clipping);
        assert!(reader.read().is_none());
        let mut second = Meter::listen();
        assert!(second.read().is_none());
        after(before(&[i16::MIN; 480]).unwrap(), &[0; 480]);
        let frame = reader.read().unwrap();
        assert!(frame.clipping);
        assert_eq!(frame.output_db, -100.);
        assert_eq!(second.read(), Some(frame));
        drop(reader);
        after(before(&[0; 480]).unwrap(), &[0; 480]);
        let silent = second.read().unwrap();
        assert_eq!(silent.input_db, -100.);
        assert!(!silent.clipping);
        drop(second);
        assert!(before(&source).is_none());
        assert!(Meter::listen().read().is_none());
    }
}
