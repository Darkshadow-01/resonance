//! Persistent local brute-force brake (ticket 09).
//!
//! **Honest scope:** this is a *local* delay/lockout heuristic for a desktop
//! client — it slows down credential guessing against a Subsonic server from
//! this machine's UI. It is **not a security boundary**: state lives in the
//! local SQLite file (plaintext, protected only by 0600 permissions), the
//! key is `(server_id, username)` so cycling usernames or servers bypasses
//! it, and anyone with write access to the app data directory can reset it
//! (including "Delete All Data"). Real brute-force protection belongs on the
//! server.
//!
//! Semantics (kept from the original in-memory limiter, now persisted):
//! - 3 consecutive failures → lockout; `check()` denies during the lockout.
//! - Lockouts back off exponentially: 30s, 60s, 120s, 240s, 480s, capped at
//!   15 minutes (`backoff_secs`). `lockout_count` remembers how many lockouts
//!   a key has served, so the schedule survives restarts.
//! - An expired lockout clears the failure counter (the next attempt is
//!   allowed) but keeps `lockout_count`, so the *next* lockout is longer.
//! - Success (`record_success`) resets everything.

use crate::error::{AppError, AppResult};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Consecutive failures before the first lockout.
const LOCKOUT_THRESHOLD: u32 = 3;
/// Duration of the first lockout; doubles per subsequent lockout.
const BASE_BACKOFF_SECS: u64 = 30;
/// Backoff cap (~15 minutes).
const MAX_BACKOFF_SECS: u64 = 900;

/// DDL for the persistent brute-force brake. The table is created by the
/// rate limiter's own connection and by `db::init_db_at`, so the main
/// connection (e.g. Delete All Data) sees it.
const RATE_LIMIT_DDL: &str = "
    CREATE TABLE IF NOT EXISTS rate_limit_state (
        server_id TEXT NOT NULL,
        username TEXT NOT NULL,
        failure_count INTEGER NOT NULL DEFAULT 0,
        lockout_count INTEGER NOT NULL DEFAULT 0,
        lockout_until INTEGER,
        updated_at INTEGER NOT NULL,
        PRIMARY KEY (server_id, username)
    );
";

/// Ensure the rate-limit table exists on `conn` (used by DB init).
pub(crate) fn ensure_schema(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(RATE_LIMIT_DDL)?;
    Ok(())
}

/// Delete every rate-limit row. Tolerates a connection whose schema never
/// created the table (e.g. an in-memory test DB).
pub fn wipe_state(conn: &Connection) -> AppResult<()> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS(
             SELECT 1 FROM sqlite_master
             WHERE type = 'table' AND name = 'rate_limit_state'
         )",
        [],
        |row| row.get(0),
    )?;
    if exists {
        conn.execute("DELETE FROM rate_limit_state", [])?;
    }
    Ok(())
}

/// Exponential backoff for lockout number `lockout_count` (1-based):
/// 30s, 60s, 120s, 240s, 480s, then capped at 900s (15 min).
pub fn backoff_secs(lockout_count: u32) -> u64 {
    if lockout_count == 0 {
        return 0;
    }
    let doublings = u64::from(lockout_count - 1).min(16); // 16 shifts can't overflow u64
    BASE_BACKOFF_SECS
        .saturating_mul(1u64 << doublings)
        .min(MAX_BACKOFF_SECS)
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Keyed failure counter + lockout schedule, persisted in SQLite table
/// `rate_limit_state`.
pub struct RateLimitState {
    conn: Mutex<Connection>,
}

#[allow(clippy::new_without_default)]
impl RateLimitState {
    /// In-memory database — unit tests and the last-resort fallback when the
    /// app DB file cannot be opened. Mirrors `db::in_memory_db`: opening an
    /// in-memory SQLite database only fails under OS resource exhaustion.
    #[allow(clippy::expect_used)]
    pub fn new() -> Self {
        Self::open_conn(Connection::open_in_memory().expect("in-memory rate limit db"))
    }

    /// File-backed (persists across restarts): opens `path` (the same
    /// SQLite file as `DbState`) and ensures the table exists.
    pub fn open(path: &Path) -> AppResult<Self> {
        let conn = Connection::open(path)?;
        Ok(Self::open_conn(conn))
    }

    /// Production constructor: open the app DB file at `path`, falling back
    /// to in-memory (with a warning) rather than failing app startup — a
    /// brake that cannot open its table must not brick login.
    pub fn open_or_memory(path: &Path) -> Self {
        match Self::open(path) {
            Ok(state) => state,
            Err(e) => {
                tracing::warn!(
                    target: "rate_limit",
                    "persistent rate limiter unavailable ({e}); falling back to in-memory (state will not survive restart)"
                );
                Self::new()
            }
        }
    }

    fn open_conn(conn: Connection) -> Self {
        // Mirror the pragma set on every other connection we open.
        let _ = conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA secure_delete = ON;",
        );
        if let Err(e) = conn.execute_batch(RATE_LIMIT_DDL) {
            // The limiter degrades to a per-process brake without the table;
            // say so once rather than failing `check()` with no explanation.
            tracing::warn!(target: "rate_limit", "rate-limit DDL failed: {e}");
        }
        Self {
            conn: Mutex::new(conn),
        }
    }

    fn lock(&self) -> AppResult<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|e| AppError::System(e.to_string()))
    }

    /// Deny the attempt while the key is locked out; clears an expired
    /// lockout (failure counter resets, `lockout_count` is kept so the next
    /// lockout is longer).
    pub fn check(&self, server_id: &str, username: &str) -> AppResult<()> {
        let conn = self.lock()?;
        let now = now_secs();
        let until: Option<i64> = conn
            .query_row(
                "SELECT lockout_until FROM rate_limit_state
                 WHERE server_id = ?1 AND username = ?2",
                params![server_id, username],
                |row| row.get::<_, Option<i64>>(0),
            )
            .optional()? // no row
            .flatten(); // row present but lockout_until IS NULL
        match until {
            Some(until) if until > now => Err(AppError::Authentication(
                "Too many failed attempts. Try again later.".into(),
            )),
            Some(until) if until > 0 => {
                // Lockout expired: allow the attempt, reset the counter.
                conn.execute(
                    "UPDATE rate_limit_state
                     SET failure_count = 0, lockout_until = NULL, updated_at = ?3
                     WHERE server_id = ?1 AND username = ?2",
                    params![server_id, username, now],
                )?;
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Record a failed authenticated attempt for `(server_id, username)`.
    /// Logs and continues on DB errors: losing a count degrades to no brake,
    /// which the doc comment already declares is not a security boundary.
    pub fn record_failure(&self, server_id: &str, username: &str) {
        let now = now_secs();
        let result: AppResult<()> = (|| {
            let conn = self.lock()?;
            let (failures, until, lockouts): (u32, Option<i64>, u32) = conn
                .query_row(
                    "SELECT failure_count, lockout_until, lockout_count
                     FROM rate_limit_state
                     WHERE server_id = ?1 AND username = ?2",
                    params![server_id, username],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()?
                .unwrap_or((0, None, 0));

            let active_lockout = until.unwrap_or(0) > now;
            let failures = failures + 1;
            let (lockouts, until) = if failures >= LOCKOUT_THRESHOLD && !active_lockout {
                // Entering (or re-entering after expiry) a lockout: escalate.
                let lockouts = lockouts + 1;
                (lockouts, Some(now + backoff_secs(lockouts) as i64))
            } else {
                (lockouts, until)
            };

            conn.execute(
                "INSERT INTO rate_limit_state
                     (server_id, username, failure_count, lockout_count, lockout_until, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(server_id, username) DO UPDATE SET
                    failure_count = excluded.failure_count,
                    lockout_count = excluded.lockout_count,
                    lockout_until = excluded.lockout_until,
                    updated_at = excluded.updated_at",
                params![server_id, username, failures, lockouts, until, now],
            )?;
            Ok(())
        })();
        if let Err(e) = result {
            tracing::warn!(target: "rate_limit", "record_failure failed: {e}");
        }
    }

    /// Drop the key's row: failure counter, lockout and escalation schedule.
    pub fn reset(&self, server_id: &str, username: &str) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "DELETE FROM rate_limit_state
             WHERE server_id = ?1 AND username = ?2",
            params![server_id, username],
        )?;
        Ok(())
    }

    /// Successful authenticated attempt: full reset (counter, lockout, and
    /// escalation schedule) for `(server_id, username)`.
    pub fn record_success(&self, server_id: &str, username: &str) {
        if let Err(e) = self.reset(server_id, username) {
            tracing::warn!(target: "rate_limit", "record_success failed: {e}");
        }
    }

    /// Current consecutive failure count for a key (0 when no row). Exposed
    /// for tests and diagnostics; propagates a poisoned state lock.
    pub fn failure_count(&self, server_id: &str, username: &str) -> AppResult<u32> {
        let conn = self.lock()?;
        Ok(conn
            .query_row(
                "SELECT failure_count FROM rate_limit_state
                 WHERE server_id = ?1 AND username = ?2",
                params![server_id, username],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or(0))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    const A: (&str, &str) = ("srv-a", "alice");

    #[test]
    fn fresh_state_allows_access() {
        let rl = RateLimitState::new();
        assert!(rl.check(A.0, A.1).is_ok());
    }

    #[test]
    fn two_failures_still_allow_access() {
        let rl = RateLimitState::new();
        rl.record_failure(A.0, A.1);
        rl.record_failure(A.0, A.1);
        assert!(rl.check(A.0, A.1).is_ok());
    }

    #[test]
    fn three_failures_triggers_lockout() {
        let rl = RateLimitState::new();
        rl.record_failure(A.0, A.1);
        rl.record_failure(A.0, A.1);
        rl.record_failure(A.0, A.1);
        let result = rl.check(A.0, A.1);
        assert!(result.is_err());
        match result.unwrap_err() {
            crate::error::AppError::Authentication(msg) => {
                assert!(msg.contains("Too many failed attempts"));
            }
            other => panic!("Expected Authentication error, got {:?}", other),
        }
    }

    #[test]
    fn fourth_failure_still_lockout() {
        let rl = RateLimitState::new();
        for _ in 0..4 {
            rl.record_failure(A.0, A.1);
        }
        assert!(rl.check(A.0, A.1).is_err());
    }

    #[test]
    fn success_resets_counter() {
        let rl = RateLimitState::new();
        rl.record_failure(A.0, A.1);
        rl.record_failure(A.0, A.1);
        rl.record_success(A.0, A.1);
        // Counter reset to 0, two more failures allowed
        rl.record_failure(A.0, A.1);
        rl.record_failure(A.0, A.1);
        assert!(rl.check(A.0, A.1).is_ok());
        assert_eq!(rl.failure_count(A.0, A.1).unwrap(), 2);
    }

    #[test]
    fn success_during_lockout_clears_lockout() {
        let rl = RateLimitState::new();
        rl.record_failure(A.0, A.1);
        rl.record_failure(A.0, A.1);
        rl.record_failure(A.0, A.1);
        assert!(rl.check(A.0, A.1).is_err());
        rl.record_success(A.0, A.1);
        assert!(rl.check(A.0, A.1).is_ok());
    }

    #[test]
    fn reset_clears_failures() {
        let rl = RateLimitState::new();
        rl.record_failure(A.0, A.1);
        rl.reset(A.0, A.1).unwrap();
        assert_eq!(rl.failure_count(A.0, A.1).unwrap(), 0);
    }

    #[test]
    fn reset_after_lockout_expires() {
        let rl = RateLimitState::new();
        // Trigger lockout
        for _ in 0..3 {
            rl.record_failure(A.0, A.1);
        }
        assert!(rl.check(A.0, A.1).is_err());
        // Manually expire the lockout (set it to the past).
        {
            let conn = rl.conn.lock().unwrap();
            conn.execute(
                "UPDATE rate_limit_state SET lockout_until = 1
                 WHERE server_id = ?1 AND username = ?2",
                params![A.0, A.1],
            )
            .unwrap();
        }
        assert!(rl.check(A.0, A.1).is_ok());
        // Attempts should be reset
        assert_eq!(rl.failure_count(A.0, A.1).unwrap(), 0);
    }

    #[test]
    fn concurrent_access_does_not_panic() {
        use std::sync::Arc;
        use std::thread;

        let rl = Arc::new(RateLimitState::new());
        let mut handles = vec![];

        for _ in 0..10 {
            let rl = Arc::clone(&rl);
            handles.push(thread::spawn(move || {
                for _ in 0..5 {
                    let _ = rl.check(A.0, A.1);
                    rl.record_failure(A.0, A.1);
                    rl.record_success(A.0, A.1);
                }
            }));
        }

        for h in handles {
            h.join().unwrap();
        }
        // After all threads, success was last so state should be clean
        assert!(rl.check(A.0, A.1).is_ok());
    }

    // --- Ticket 09: persistence, backoff, per-key isolation ---------------

    /// Schedule: 30s, 60s, 120s, 240s, 480s, then capped at 900s (15 min).
    #[test]
    fn backoff_schedule_is_exponential_and_capped() {
        assert_eq!(backoff_secs(0), 0);
        assert_eq!(backoff_secs(1), 30);
        assert_eq!(backoff_secs(2), 60);
        assert_eq!(backoff_secs(3), 120);
        assert_eq!(backoff_secs(4), 240);
        assert_eq!(backoff_secs(5), 480);
        assert_eq!(backoff_secs(6), 900);
        assert_eq!(backoff_secs(7), 900);
        assert_eq!(backoff_secs(100), 900, "never exceeds the 15-minute cap");
    }

    /// Failure counters and the lockout survive re-creating the state over
    /// the same database file (process restart).
    #[test]
    fn lockout_survives_state_recreation() {
        let dir = std::env::temp_dir().join(format!("resonance_rl_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("resonance.sqlite");

        {
            let rl = RateLimitState::open(&path).unwrap();
            for _ in 0..3 {
                rl.record_failure(A.0, A.1);
            }
            assert!(rl.check(A.0, A.1).is_err());
            assert_eq!(rl.failure_count(A.0, A.1).unwrap(), 3);
        } // state dropped — simulates process exit

        let rl = RateLimitState::open(&path).unwrap(); // fresh state, same db
        assert!(
            rl.check(A.0, A.1).is_err(),
            "lockout must survive state re-creation"
        );
        assert_eq!(
            rl.failure_count(A.0, A.1).unwrap(),
            3,
            "failure count must survive state re-creation"
        );

        // Expiry is persisted too: backdating the deadline unlocks.
        {
            let conn = rl.conn.lock().unwrap();
            conn.execute("UPDATE rate_limit_state SET lockout_until = 1", [])
                .unwrap();
        }
        assert!(rl.check(A.0, A.1).is_ok());
        assert_eq!(rl.failure_count(A.0, A.1).unwrap(), 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// After an expired lockout, the next lockout is twice as long (the
    /// schedule escalates across lockouts, not just within one).
    #[test]
    fn second_lockout_doubles_the_first() {
        let rl = RateLimitState::new();
        for _ in 0..3 {
            rl.record_failure(A.0, A.1);
        }
        assert!(rl.check(A.0, A.1).is_err());
        let first = {
            let conn = rl.conn.lock().unwrap();
            let until: i64 = conn
                .query_row("SELECT lockout_until FROM rate_limit_state", [], |r| {
                    r.get(0)
                })
                .unwrap();
            until - now_secs()
        };
        assert_eq!(first, 30, "first lockout is 30s");

        // Expire it, then fail three more times.
        {
            let conn = rl.conn.lock().unwrap();
            conn.execute("UPDATE rate_limit_state SET lockout_until = 1", [])
                .unwrap();
        }
        assert!(rl.check(A.0, A.1).is_ok());
        for _ in 0..3 {
            rl.record_failure(A.0, A.1);
        }
        assert!(rl.check(A.0, A.1).is_err());
        let second = {
            let conn = rl.conn.lock().unwrap();
            let until: i64 = conn
                .query_row("SELECT lockout_until FROM rate_limit_state", [], |r| {
                    r.get(0)
                })
                .unwrap();
            until - now_secs()
        };
        assert!(
            (59..=60).contains(&second),
            "second lockout must be ~60s, got {second}"
        );
    }

    /// A lockout for one (server, user) key must not affect any other key.
    #[test]
    fn lockout_is_isolated_per_server_and_user() {
        let rl = RateLimitState::new();
        for _ in 0..3 {
            rl.record_failure("srv-a", "alice");
        }
        assert!(rl.check("srv-a", "alice").is_err(), "offending key locked");
        assert!(
            rl.check("srv-b", "alice").is_ok(),
            "same user on another server must not be locked"
        );
        assert!(
            rl.check("srv-a", "bob").is_ok(),
            "another user on the same server must not be locked"
        );
        assert!(rl.check("srv-b", "carol").is_ok());
    }

    /// The counter is keyed, not global: fresh keys never see foreign failures.
    #[test]
    fn failure_counts_are_per_key() {
        let rl = RateLimitState::new();
        rl.record_failure("srv-a", "alice");
        rl.record_failure("srv-a", "alice");
        assert_eq!(rl.failure_count("srv-a", "alice").unwrap(), 2);
        assert_eq!(rl.failure_count("srv-b", "alice").unwrap(), 0);
        assert_eq!(rl.failure_count("srv-a", "bob").unwrap(), 0);
    }

    #[test]
    fn wipe_state_clears_all_keys() {
        let conn = crate::db::in_memory_db();
        ensure_schema(&conn).unwrap();
        conn.execute(
            "INSERT INTO rate_limit_state (server_id, username, failure_count, lockout_count, updated_at)
             VALUES ('srv-a', 'alice', 1, 0, 0)",
            [],
        )
        .unwrap();
        wipe_state(&conn).unwrap();
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM rate_limit_state", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 0);
    }

    #[test]
    fn wipe_state_tolerates_missing_table() {
        let conn = crate::db::in_memory_db();
        wipe_state(&conn).unwrap();
    }
}
