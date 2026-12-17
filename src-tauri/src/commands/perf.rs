//! Thin Tauri adapters over `resonance_core::perf`, which owns the probes.
//!
//! Both numbers are environment-bound and stay on the user's machine: the
//! Diagnostics panel reads them on demand and puts them in the local JSON
//! export. Nothing is uploaded.

/// Resident set size of this process, in MiB (`None` off Linux).
#[tauri::command]
pub fn get_process_rss_mb() -> Option<u64> {
    resonance_core::perf::process_rss_mb()
}

/// Realtime CPU cost of the 10-band EQ stage at 48 kHz stereo, % of one core.
#[tauri::command]
pub fn get_eq_cpu_pct() -> f64 {
    resonance_core::perf::eq_cpu_pct(48_000, 2)
}
