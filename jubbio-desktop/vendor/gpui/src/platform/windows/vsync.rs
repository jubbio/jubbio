use std::{
    sync::LazyLock,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use util::ResultExt;
use windows::Win32::{
    Foundation::{HANDLE, HWND},
    Graphics::Dwm::{DWM_TIMING_INFO, DwmFlush, DwmGetCompositionTimingInfo},
    System::{
        LibraryLoader::{GetModuleHandleW, GetProcAddress},
        Performance::QueryPerformanceFrequency,
    },
};
use windows::core::{s, w};

static QPC_TICKS_PER_SECOND: LazyLock<u64> = LazyLock::new(|| {
    let mut frequency = 0;
    // On systems that run Windows XP or later, the function will always succeed and
    // will thus never return zero.
    unsafe { QueryPerformanceFrequency(&mut frequency).unwrap() };
    frequency as u64
});

const VSYNC_INTERVAL_THRESHOLD: Duration = Duration::from_millis(1);
const DEFAULT_VSYNC_INTERVAL: Duration = Duration::from_micros(16_666); // ~60Hz

pub(crate) struct VSyncProvider {
    interval: Duration,
    compositor_clock: Option<CompositorClock>,
    legacy_benchmark: bool,
}

type CompositorClock = unsafe extern "system" fn(u32, *const HANDLE, u32) -> u32;

impl VSyncProvider {
    pub(crate) fn new() -> Self {
        let interval = get_dwm_interval()
            .context("Failed to get DWM interval")
            .log_err()
            .unwrap_or(DEFAULT_VSYNC_INTERVAL);
        let benchmark = std::env::var_os("JUBBIO_BENCH").is_some_and(|value| !value.is_empty());
        let legacy_benchmark = benchmark && std::env::var_os("JUBBIO_BENCH_LEGACY_VSYNC").is_some();
        // DirectComposition is already loaded by the Windows backend. The compositor
        // clock export is available on Windows 11, so resolve it for Windows 10 support.
        let compositor_clock = if legacy_benchmark {
            None
        } else {
            unsafe {
                GetModuleHandleW(w!("dcomp.dll")).ok().and_then(|module| {
                    GetProcAddress(module, s!("DCompositionWaitForCompositorClock")).map(|address| {
                        std::mem::transmute::<unsafe extern "system" fn() -> isize, CompositorClock>(address)
                    })
                })
            }
        };
        if benchmark {
            eprintln!(
                "bench-vsync compositor_clock={} legacy_override={} interval_ms={:.2}",
                compositor_clock.is_some(),
                legacy_benchmark,
                interval.as_secs_f64() * 1000.0
            );
        }
        Self {
            interval,
            compositor_clock,
            legacy_benchmark,
        }
    }

    pub(crate) fn wait_for_vsync(&self, software_rendering: bool) {
        let vsync_start = Instant::now();
        let wait_succeeded = if let Some(wait) = self.compositor_clock {
            // Unlike DwmFlush, the clock doesn't wait for outstanding surface updates.
            let timeout = self.interval.as_micros().div_ceil(1_000) as u32;
            unsafe { wait(0, std::ptr::null(), timeout) == 0 }
        } else if software_rendering && !self.legacy_benchmark {
            // Older Windows versions have no compositor clock. Keep the application
            // responsive even when the software compositor cannot keep up.
            false
        } else {
            unsafe { DwmFlush().is_ok() }
        };
        let elapsed = vsync_start.elapsed();
        // A hidden or sleeping display can return immediately. Fill in only the
        // remainder of the interval so a timeout doesn't add a second wait.
        if !wait_succeeded || elapsed < VSYNC_INTERVAL_THRESHOLD {
            let remaining = self.interval.saturating_sub(elapsed);
            if !remaining.is_zero() {
                std::thread::sleep(remaining);
            }
        }
    }
}

fn get_dwm_interval() -> Result<Duration> {
    let mut timing_info = DWM_TIMING_INFO {
        cbSize: std::mem::size_of::<DWM_TIMING_INFO>() as u32,
        ..Default::default()
    };
    unsafe { DwmGetCompositionTimingInfo(HWND::default(), &mut timing_info) }?;
    refresh_interval(timing_info.qpcRefreshPeriod, *QPC_TICKS_PER_SECOND)
        .or_else(|| {
            refresh_interval(
                timing_info.rateRefresh.uiDenominator as u64,
                timing_info.rateRefresh.uiNumerator as u64,
            )
        })
        .context("DWM did not report a valid refresh period")
}

fn refresh_interval(ticks: u64, ticks_per_second: u64) -> Option<Duration> {
    let interval = Duration::try_from_secs_f64(ticks as f64 / ticks_per_second as f64).ok()?;
    (VSYNC_INTERVAL_THRESHOLD..=Duration::from_millis(100))
        .contains(&interval)
        .then_some(interval)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn display_refresh_ratio_is_valid_even_when_ticks_per_second_is_below_one_million() {
        assert_eq!(refresh_interval(1_001, 60_000), Some(Duration::from_nanos(16_683_333)));
        assert_eq!(refresh_interval(1, 0), None);
        assert_eq!(refresh_interval(60, 10_000_000), None);
    }
}
