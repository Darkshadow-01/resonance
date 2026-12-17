//! Environment-bound performance measurements, owned by the core.
//!
//! Two numbers that only mean something measured on the machine that runs the
//! app, so both the CI eval harness and the Diagnostics panel ask this module
//! rather than reimplementing the probe:
//!
//! - [`process_rss_mb`] reads this process's resident memory from Linux
//!   `/proc/self/status` (the in-app half of `app.rss_mb`).
//! - [`eq_cpu_pct`] times the ten-band equaliser's DSP stage over a fixed
//!   buffer and reports its cost as a percentage of one core at realtime
//!   (`audio.eq_cpu_pct`). Pure arithmetic, no device, no threads.

use std::f32::consts::PI;
use std::hint::black_box;
use std::time::Instant;

use crate::audio::dsp::{Eq, EQ_BANDS_HZ};

/// Resident set size of this process, in MiB.
///
/// `None` off Linux (macOS/Windows have no `/proc`) or when `/proc` is not
/// mounted (some sandboxes), so a caller renders "—" rather than a wrong
/// number.
pub fn process_rss_mb() -> Option<u64> {
    process_rss_mb_at("/proc/self/status")
}

fn process_rss_mb_at(status_path: &str) -> Option<u64> {
    let text = std::fs::read_to_string(status_path).ok()?;
    parse_vm_rss_kb(&text).map(|kb| kb / 1024)
}

/// Pull `VmRSS:  123456 kB` out of a `/proc/<pid>/status` body.
///
/// Pure and total: any line that is not a well-formed `VmRSS` entry is
/// skipped, so a kernel that renames or reformats the field degrades to
/// `None` — the metric goes missing, it does not become wrong.
fn parse_vm_rss_kb(status: &str) -> Option<u64> {
    status.lines().find_map(|line| {
        let rest = line.strip_prefix("VmRSS:")?;
        rest.trim()
            .strip_suffix("kB")
            .map(str::trim)?
            .parse::<u64>()
            .ok()
    })
}

/// Every band engaged, ±dB — a realistic shaped preset, not a flat EQ the
/// engine could skip.
const BENCH_GAINS_DB: [f32; EQ_BANDS_HZ.len()] =
    [6.0, -4.0, 3.0, 5.0, -3.0, 4.0, -5.0, 3.0, -4.0, 2.0];
const BENCH_SAMPLE_RATE: u32 = 48_000;
const BENCH_SECONDS: usize = 2;

/// Realtime CPU cost of the ten-band equaliser, as a percentage of one core.
///
/// Processes `BENCH_SECONDS` of a 440 Hz sine through a shaped 10-band EQ at
/// `sample_rate` / `channels` and returns `elapsed / audio_duration * 100`.
/// An untimed pass warms the filters and caches; the timed pass runs on a
/// fresh buffer through the same [`Eq::process_interleaved`] call the audio
/// thread uses. A zero sample rate falls back to 48 kHz.
pub fn eq_cpu_pct(sample_rate: u32, channels: usize) -> f64 {
    let rate = if sample_rate == 0 {
        BENCH_SAMPLE_RATE
    } else {
        sample_rate
    };
    let channels = channels.max(1);
    let frames = rate as usize * BENCH_SECONDS;
    let mut audio = Vec::with_capacity(frames * channels);
    for frame in 0..frames {
        let t = frame as f32 / rate as f32;
        let sample = (2.0 * PI * 440.0 * t).sin() * 0.25;
        for _ in 0..channels {
            audio.push(sample);
        }
    }

    let mut eq = Eq::new(rate as f32, channels);
    eq.set_all_gains_db(&BENCH_GAINS_DB);
    let mut warmup = audio.clone();
    eq.process_interleaved(&mut warmup);
    eq.reset();

    let start = Instant::now();
    eq.process_interleaved(&mut audio);
    black_box(&audio);
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    let audio_ms = frames as f64 / f64::from(rate) * 1000.0;
    elapsed_ms / audio_ms * 100.0
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn parses_vm_rss_out_of_a_status_body() {
        let body = "Name:\tresonance\nVmPeak:\t 900000 kB\nVmRSS:\t  123456 kB\nThreads:\t8\n";
        assert_eq!(parse_vm_rss_kb(body), Some(123_456));
    }

    #[test]
    fn tolerates_tabs_and_missing_field() {
        assert_eq!(parse_vm_rss_kb("VmRSS:\t2097152 kB"), Some(2_097_152));
        assert_eq!(parse_vm_rss_kb("Name:\tresonance\n"), None);
        // A malformed value must be None, not a wrong number.
        assert_eq!(parse_vm_rss_kb("VmRSS:\t  abc kB"), None);
    }

    #[test]
    fn missing_proc_file_is_none_not_panic() {
        assert_eq!(process_rss_mb_at("/proc/self/definitely-not-here"), None);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn reads_this_process_rss_on_linux() {
        // On Linux this must resolve, and a live process has a non-zero RSS.
        let mb = process_rss_mb().expect("VmRSS readable on Linux");
        assert!(mb > 0, "a live process has non-zero RSS, got {mb} MiB");
    }

    #[test]
    fn eq_cpu_pct_is_a_positive_finite_fraction_of_a_core() {
        let pct = eq_cpu_pct(BENCH_SAMPLE_RATE, 2);
        assert!(pct.is_finite(), "eq cpu: {pct}");
        assert!(pct > 0.0, "eq cpu: {pct}");
        assert!(pct < 1_000.0, "eq cpu: {pct}");
    }

    #[test]
    fn zero_sample_rate_falls_back_instead_of_dividing_by_zero() {
        let pct = eq_cpu_pct(0, 0);
        assert!(pct.is_finite() && pct > 0.0, "eq cpu: {pct}");
    }
}
