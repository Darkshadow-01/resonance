//! Ticket 23 (Rust half): process-local panic bookkeeping.
//!
//! Zero telemetry by design: nothing is persisted and nothing leaves the
//! process. A panic is recorded in memory (a monotonic counter plus a ring of
//! the last [`RING_CAPACITY`] events, mirroring the frontend ring buffer) and
//! logged locally with message + location + timestamp only — never a
//! backtrace, env vars, or any network I/O.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Newest panic events retained in memory (ticket 40 diagnostics).
pub const RING_CAPACITY: usize = 50;

/// One recorded panic: when it happened, where, and a length-capped message.
#[derive(Debug, Clone)]
pub struct PanicEvent {
    pub timestamp_ms: u64,
    pub message: String,
    pub location: Option<String>,
    /// Coarse dedup key — see [`fingerprint`]. Two panics from the same bug
    /// share it however their data differs.
    pub fingerprint: String,
}

/// The build component of a [`fingerprint`]: this crate's version.
///
/// A compiler-injected build hash is not available to the code (there is no
/// `vergen`/build-id step), and inventing one would be worse than naming what
/// the key actually varies with — so a fingerprint from 0.1.0 and one from a
/// later release are separate, and two panics from the same binary are not.
const BUILD: &str = env!("CARGO_PKG_VERSION");

/// A coarse dedup key for a panic: the same bug, whatever its data.
///
/// This process records no backtrace (ticket 23's telemetry rule), so there is
/// no symbol to hash. The location is the closest stable "where" the hook
/// holds — a symbol proxy — and the message is reduced to its **shape**:
/// quoted spans are dropped, runs of digits collapse to `#`, and whitespace is
/// normalised to single spaces. So `failed to open tr-1: no such file` and
/// `failed to open tr-2: no such file` share a fingerprint, while two different
/// failures in the same function stay apart.
pub fn fingerprint(message: &str, location: Option<&str>) -> String {
    let mut masked = String::with_capacity(message.len());
    let mut quote: Option<char> = None;
    let mut digits = false;

    for ch in message.chars() {
        if let Some(q) = quote {
            // Inside a quoted span: drop the content, but keep the span itself
            // as a single `*`, so its presence still distinguishes two shapes.
            if ch == q {
                quote = None;
                digits = false;
                masked.push('*');
            }
            continue;
        }
        match ch {
            '"' | '\'' | '`' => quote = Some(ch),
            c if c.is_ascii_digit() => {
                if !digits {
                    masked.push('#');
                    digits = true;
                }
            }
            c if c.is_whitespace() => {
                digits = false;
                if !masked.ends_with(' ') {
                    masked.push(' ');
                }
            }
            c => {
                digits = false;
                masked.push(c);
            }
        }
    }

    let shape: String = masked.trim().chars().take(120).collect();
    format!(
        "{BUILD}:{}:{shape}",
        location.unwrap_or("<unknown location>")
    )
}

#[derive(Debug)]
struct PanicStats {
    count: u64,
    events: Vec<PanicEvent>, // oldest first, capped at RING_CAPACITY
}

// Const-init: `Mutex::new` and `Vec::new` are both const.
static STATS: Mutex<PanicStats> = Mutex::new(PanicStats {
    count: 0,
    events: Vec::new(),
});

/// Run `f` against the stats, recovering from a poisoned lock: the only code
/// that can panic while holding it is the panic hook itself, and after a
/// poison the data we care about (a counter + a ring) is still intact.
fn with_stats<T>(f: impl FnOnce(&mut PanicStats) -> T) -> T {
    let mut guard = match STATS.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    f(&mut guard)
}

/// Bump the counter and push one event into the ring.
fn record(event: PanicEvent) {
    with_stats(|stats| {
        stats.count = stats.count.saturating_add(1);
        stats.events.push(event);
        if stats.events.len() > RING_CAPACITY {
            // O(RING_CAPACITY), but panics are rare — no ring buffer type
            // needed for this.
            stats.events.remove(0);
        }
    })
}

/// Total panics recorded since process start (ticket 40).
pub fn panic_count() -> u64 {
    with_stats(|stats| stats.count)
}

/// Snapshot of recent panics, oldest first, capped at [`RING_CAPACITY`].
/// In-memory only — never persisted.
pub fn recent_panics() -> Vec<PanicEvent> {
    with_stats(|stats| stats.events.clone())
}

/// Display message from a panic payload without assuming its type, capped so
/// a hostile/huge panic string cannot bloat the ring.
fn payload_message(payload: &(dyn std::any::Any + Send)) -> String {
    let raw = if let Some(s) = payload.downcast_ref::<&'static str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "non-string panic payload".to_string()
    };
    let mut msg: String = raw.chars().take(500).collect();
    if raw.len() > msg.len() {
        msg.push('…');
    }
    msg
}

/// Install the process-wide panic hook. Idempotent: a second call is a no-op
/// so setup can defensively re-invoke it without stacking hooks.
pub fn install_panic_hook() {
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::panic::set_hook(Box::new(|info| {
        // This closure must never panic: no unwrap/expect, only infallible
        // formatting, `eprintln!`, and `tracing` (both swallow failures).
        let message = payload_message(info.payload());
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()));
        let timestamp_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        let loc = location.as_deref().unwrap_or("<unknown location>");

        // Redacted, local-only: message + location + timestamp. No backtrace,
        // no env vars, no telemetry.
        eprintln!("resonance panicked at {loc} (t={timestamp_ms}ms): {message}");
        tracing::error!(
            target: "panic",
            location = %loc,
            timestamp_ms,
            message = %message
        );

        // Borrow of `location`/`message` ends above; record afterwards.
        let fingerprint = fingerprint(&message, location.as_deref());
        record(PanicEvent {
            timestamp_ms,
            message,
            location,
            fingerprint,
        });
    }));
}

/// Ticket 40 diagnostics surface: current panic count, in-memory only.
#[tauri::command]
pub fn get_panic_count() -> u64 {
    panic_count()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    /// Both tests below write to the process-global panic ring: the ring
    /// test pushes `RING_CAPACITY + 10` events, which would evict the hook
    /// test's marker between its record and its read. Serialise them the
    /// same way `ACTIVE_SYNC_TEST_LOCK` serialises the sync registry tests.
    static RING_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn install_is_idempotent_and_hook_counts_and_records_panics() {
        let _guard = RING_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        install_panic_hook();
        install_panic_hook(); // must be a no-op, not a stacked hook

        let before = panic_count();
        let marker = "panic_stats hook marker 23-unique";
        let result = std::panic::catch_unwind(|| panic!("{}", marker));
        assert!(result.is_err());

        // `>` rather than `== before + 1`: the hook is process-global, so an
        // unrelated test panicking on another thread may bump the counter too.
        assert!(
            panic_count() > before,
            "counter must advance by at least one"
        );

        let events = recent_panics();
        let hit = events
            .iter()
            .find(|e| e.message.contains(marker))
            .expect("hook must record the panic message");
        assert!(hit.location.is_some(), "hook must record a location");
        assert!(hit.timestamp_ms > 0, "hook must record a timestamp");
        assert!(
            hit.fingerprint.starts_with(env!("CARGO_PKG_VERSION")),
            "fingerprint must carry the build: {}",
            hit.fingerprint
        );
        assert!(
            hit.fingerprint.contains("panic_stats.rs"),
            "fingerprint must carry the location: {}",
            hit.fingerprint
        );
    }

    #[test]
    fn fingerprint_groups_one_bug_and_separates_another() {
        let site = Some("src/audio/engine.rs:10:1");
        let a = fingerprint("failed to open tr-1: no such file", site);
        let b = fingerprint("failed to open tr-2: no such file", site);
        assert_eq!(a, b, "same bug, different data → one fingerprint");

        let other_site = fingerprint("failed to open tr-1: no such file", Some("src/db.rs:4:1"));
        assert_ne!(a, other_site, "different location → different fingerprint");

        let other_bug = fingerprint("failed to open tr-1: permission denied", site);
        assert_ne!(a, other_bug, "different failure → different fingerprint");

        assert!(fingerprint("no server configured", None).contains("<unknown location>"));
    }

    #[test]
    fn fingerprint_masks_quoted_data_and_digit_runs() {
        let f = fingerprint(
            "unexpected status 503 from 'https://h/rest/x?u=alice'",
            None,
        );
        assert!(f.contains("unexpected status # from *"), "{f}");
        assert!(!f.contains("503"), "digit run masked: {f}");
        assert!(!f.contains("https"), "quoted span dropped: {f}");
        assert!(!f.contains("alice"), "quoted credentials dropped: {f}");
    }

    #[test]
    fn fingerprint_is_length_capped() {
        let f = fingerprint(&"x".repeat(500), None);
        assert!(f.len() < 200, "shape must be capped: {} chars", f.len());
    }

    #[test]
    fn ring_keeps_only_the_newest_events() {
        let _guard = RING_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Push past the cap: the oldest of these must be evicted, the newest
        // kept, and the length must sit exactly at RING_CAPACITY.
        for i in 0..(RING_CAPACITY + 10) {
            record(PanicEvent {
                timestamp_ms: i as u64,
                message: format!("ring-{i}"),
                location: None,
                fingerprint: String::new(),
            });
        }
        let events = recent_panics();
        assert_eq!(events.len(), RING_CAPACITY);
        let newest = format!("ring-{}", RING_CAPACITY + 9);
        assert!(
            events.iter().any(|e| e.message == newest),
            "newest event must be kept"
        );
        assert!(
            !events.iter().any(|e| e.message == "ring-0"),
            "oldest event must be evicted"
        );
    }
}
