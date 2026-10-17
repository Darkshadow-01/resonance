//! Two environment-bound performance numbers, measured where they are real:
//! inside the process, on the user's machine.
//!
//! `docs/eval.md` declares `app.rss_mb` as a metric. It cannot be gated in CI:
//! a resident-memory figure read in a headless container says nothing about a
//! Linux desktop with a 50 000-track library loaded. The honest home for it is
//! the diagnostics panel, which reads it from this command on demand — a local
//! read of the process's own `/proc/self/status`, no network, no telemetry.

/// Resident set size of this process, in MiB.
///
/// `None` off Linux (macOS/Windows have no `/proc`) or when `/proc` is not
/// mounted (some sandboxes). The panel renders "—" in that case rather than a
/// wrong number — the same rule the rest of diagnostics follows.
#[tauri::command]
pub fn get_process_rss_mb() -> Option<u64> {
    process_rss_mb("/proc/self/status")
}

fn process_rss_mb(status_path: &str) -> Option<u64> {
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
        assert_eq!(process_rss_mb("/proc/self/definitely-not-here"), None);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn reads_this_process_rss_on_linux() {
        // On Linux this must resolve, and a live process has a non-zero RSS.
        let mb = process_rss_mb("/proc/self/status").expect("VmRSS readable on Linux");
        assert!(mb > 0, "a live process has non-zero RSS, got {mb} MiB");
    }
}
