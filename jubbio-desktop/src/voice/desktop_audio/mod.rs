//! Desktop sound for screen shares (React `screenShareAudio.ts`, `restrictOwnAudio: true`): everything the PC plays except
//! this app, so the voices of the room never come back to the people who talk. The capture hands 10 ms stereo chunks of
//! 48 kHz sound to a channel; the engine publishes them as the `ScreenshareAudio` track.
//!
//! * Windows 10 2004+: the process-loopback capture with this process tree excluded (`windows.rs`, tested on hardware).
//! * macOS 13+: ScreenCaptureKit with `excludesCurrentProcessAudio` (`macos.rs`, not run: needs a Mac and the Screen
//!   Recording permission).
//! * Linux (PulseAudio, and PipeWire through its pulse layer): one `parec` per playing application except this one
//!   (`pulse.rs`, the parsing and mixing are unit-tested, the capture itself needs a Linux desktop).
//! * Windows before 2004 has no way to leave one app out: nothing is captured and the user is told.
use tokio::sync::mpsc::UnboundedSender;

pub const SAMPLE_RATE: u32 = 48_000;
pub const CHANNELS: u32 = 2;
/// Samples per channel of one chunk (10 ms).
pub const CHUNK: usize = (SAMPLE_RATE / 100) as usize;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::DesktopAudio;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::DesktopAudio;

// built everywhere so the parsing and the mixing are checked on every platform; only Linux starts it
#[cfg_attr(not(all(unix, not(target_os = "macos"))), allow(dead_code))]
mod pulse;
#[cfg(all(unix, not(target_os = "macos")))]
pub use pulse::DesktopAudio;

/// What a capture needs to start: where the chunks go.
pub type Chunks = UnboundedSender<Vec<i16>>;
