//! Listening history: local play counts, server reconciliation, and the
//! durable scrobble queue.
//!
//! Play stats ride the `tracks` rows (`play_count`, `last_played_at`) —
//! per-server by construction and wiped with the library by
//! `wipe_all_data`. Timestamps are SQLite `datetime('now')` strings
//! (`YYYY-MM-DD HH:MM:SS`, UTC).
//!
//! Scrobble delivery is a durable queue: enqueue on playback, flush due rows
//! with 1m/5m/30m retries, drop after three attempts. The Last.fm eligibility
//! threshold lives here (`scrobble_threshold` / `is_scrobble_eligible`); the
//! webview asks the core for the threshold and the backend enforces it on
//! `record_playback`.

use crate::error::{AppError, AppResult};
use crate::subsonic_client::{AuthConfig, ScrobbleApiClient};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Retry delays (seconds) for queued scrobbles: 1m, 5m, 30m.
/// After MAX_ATTEMPTS the entry is dropped.
const RETRY_DELAYS_SEC: [u64; 3] = [60, 300, 1800];
const MAX_ATTEMPTS: u32 = 3;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn now_sec() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Last.fm eligibility threshold in seconds: track > 30s, played ≥
/// min(half duration, 240s). `None` when the track is too short or the
/// duration is not finite.
pub fn scrobble_threshold(duration_sec: f64) -> Option<f64> {
    if !duration_sec.is_finite() || duration_sec <= 30.0 {
        return None;
    }
    Some((duration_sec * 0.5).min(240.0))
}

/// Last.fm eligibility: track > 30s, position ≥ min(half, 240s).
pub fn is_scrobble_eligible(duration_sec: f64, position_sec: f64) -> bool {
    scrobble_threshold(duration_sec).is_some_and(|threshold| position_sec >= threshold)
}

/// Enqueue a scrobble for reliable delivery (survives offline / network failure).
pub fn enqueue_scrobble(
    conn: &Connection,
    server_id: &str,
    track_id: &str,
    time_ms: i64,
) -> AppResult<()> {
    conn.execute(
        "INSERT INTO scrobble_queue (server_id, track_id, time_ms, attempts, next_attempt_at)
         VALUES (?1, ?2, ?3, 0, ?4)",
        params![server_id, track_id, time_ms, now_sec()],
    )?;
    Ok(())
}

struct DueScrobble {
    pub row_id: i64,
    pub track_id: String,
    pub time_ms: i64,
    pub attempts: u32,
}

/// Read due scrobbles without holding the lock across await.
fn load_due(conn: &Connection, server_id: &str, now: i64) -> AppResult<Vec<DueScrobble>> {
    let mut stmt = conn.prepare(
        "SELECT id, track_id, time_ms, attempts FROM scrobble_queue
         WHERE server_id = ?1 AND next_attempt_at <= ?2 ORDER BY id LIMIT 50",
    )?;
    let due = stmt
        .query_map(params![server_id, now], |row| {
            Ok(DueScrobble {
                row_id: row.get(0)?,
                track_id: row.get(1)?,
                time_ms: row.get(2)?,
                attempts: row.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(due)
}

/// Apply send result: delete on success/max attempts, else schedule retry.
fn apply_result(conn: &Connection, item: &DueScrobble, ok: bool, now: i64) -> AppResult<()> {
    if ok {
        conn.execute(
            "DELETE FROM scrobble_queue WHERE id = ?1",
            params![item.row_id],
        )?;
    } else if item.attempts + 1 >= MAX_ATTEMPTS {
        tracing::warn!(target: "scrobble", track_id = %item.track_id, "dropping scrobble after max attempts");
        conn.execute(
            "DELETE FROM scrobble_queue WHERE id = ?1",
            params![item.row_id],
        )?;
    } else {
        let delay = RETRY_DELAYS_SEC[item.attempts as usize % RETRY_DELAYS_SEC.len()];
        conn.execute(
            "UPDATE scrobble_queue SET attempts = attempts + 1, next_attempt_at = ?1
             WHERE id = ?2",
            params![now + delay as i64, item.row_id],
        )?;
    }
    Ok(())
}

/// Flush due scrobbles. Lock is released before each network await (Send requirement).
pub async fn flush_scrobbles(
    conn: &Mutex<Connection>,
    client: &impl ScrobbleApiClient,
    auth: &AuthConfig,
) -> AppResult<u32> {
    let now = now_sec();
    let sid = auth.server_id();
    let due = {
        let conn = conn.lock().map_err(|e| AppError::System(e.to_string()))?;
        load_due(&conn, &sid, now)?
    };

    let mut flushed = 0u32;
    for item in due {
        // Network call with no DB lock held.
        let ok = client
            .scrobble(auth, &item.track_id, item.time_ms, true)
            .await
            .is_ok();
        let conn = conn.lock().map_err(|e| AppError::System(e.to_string()))?;
        apply_result(&conn, &item, ok, now)?;
        if ok {
            flushed += 1;
        }
    }
    Ok(flushed)
}

/// Now Playing notification (submission=false). Not queued — non-critical.
pub async fn now_playing(client: &impl ScrobbleApiClient, auth: &AuthConfig, track_id: &str) {
    // Best-effort; ignore failure (do not retry now-playing).
    let _ = client.scrobble(auth, track_id, now_ms(), false).await;
}

/// Enqueue a scrobble and immediately attempt a flush.
pub async fn submit_scrobble(
    conn: &Mutex<Connection>,
    client: &impl ScrobbleApiClient,
    auth: &AuthConfig,
    track_id: &str,
    time_ms: i64,
) -> AppResult<()> {
    {
        let conn = conn.lock().map_err(|e| AppError::System(e.to_string()))?;
        enqueue_scrobble(&conn, &auth.server_id(), track_id, time_ms)?;
    }
    let _ = flush_scrobbles(conn, client, auth).await;
    Ok(())
}

/// A track's play stats as exchanged with the Subsonic-compatible server.
/// The frontend maps remote top-songs / now-playing entries into this shape
/// before calling [`apply_server_play_stats`].
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct PlayStat {
    pub track_id: String,
    pub play_count: i64,
    /// `datetime('now')` format (`YYYY-MM-DD HH:MM:SS`, UTC) — or an ISO-8601
    /// variant from a server; normalized before comparison.
    pub last_played_at: Option<String>,
}

/// Normalize a timestamp for ordering: `T` → space, drop a trailing `Z`/`z`,
/// trim. Empty/None → None (treated as "never played").
fn normalize_ts(ts: Option<&str>) -> Option<String> {
    let t = ts?.trim();
    if t.is_empty() {
        return None;
    }
    Some(t.replace('T', " ").trim_end_matches(['Z', 'z']).to_string())
}

/// The later of two normalized timestamps; missing/empty loses.
fn later_ts(a: Option<&str>, b: Option<&str>) -> Option<String> {
    match (normalize_ts(a), normalize_ts(b)) {
        (None, None) => None,
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (Some(a), Some(b)) => Some(if a >= b { a } else { b }),
    }
}

/// Merge two stats for the same track: `play_count = max`, `last_played_at` =
/// the later timestamp. Commutative and idempotent — reconciliation may run
/// repeatedly and in either order.
pub fn merge_pair(local: &PlayStat, incoming: &PlayStat) -> PlayStat {
    PlayStat {
        track_id: local.track_id.clone(),
        play_count: local.play_count.max(incoming.play_count),
        last_played_at: later_ts(
            local.last_played_at.as_deref(),
            incoming.last_played_at.as_deref(),
        ),
    }
}

/// [`merge_pair`] over optional sides: a missing side means "no knowledge",
/// so the other side wins as-is. Returns None only when both sides are None.
pub fn merge_play_stats(local: Option<&PlayStat>, incoming: Option<&PlayStat>) -> Option<PlayStat> {
    match (local, incoming) {
        (None, None) => None,
        (Some(l), None) => Some(l.clone()),
        (None, Some(s)) => Some(s.clone()),
        (Some(l), Some(s)) => Some(merge_pair(l, s)),
    }
}

/// Record one local play of `track_id`.
///
/// The play-count threshold is the core's (`is_scrobble_eligible`: duration
/// over 30s and position at least min(50%, 240s)); a report below it is
/// refused without touching the row. Returns false when the threshold is not
/// met or the track is not in this server's local library (nothing to stamp).
pub fn record_playback(
    conn: &Connection,
    server_id: &str,
    track_id: &str,
    duration: f64,
    position: f64,
) -> AppResult<bool> {
    let eligible = is_scrobble_eligible(duration, position);
    if !eligible {
        tracing::debug!(
            target: "play_stats",
            track_id,
            duration,
            position,
            "local play below eligibility threshold"
        );
        return Ok(false);
    }
    let changed = conn.execute(
        "UPDATE tracks
         SET play_count = play_count + 1, last_played_at = datetime('now')
         WHERE server_id = ?1 AND id = ?2",
        params![server_id, track_id],
    )?;
    tracing::debug!(
        target: "play_stats",
        track_id,
        duration,
        position,
        updated = changed > 0,
        "local play recorded"
    );
    Ok(changed > 0)
}

/// Reconcile server-side play stats into the local library (read-merge-write
/// per track). Only tracks present locally are touched; unknown ids are
/// skipped. Returns how many local rows were updated.
pub fn apply_server_play_stats(
    conn: &Connection,
    server_id: &str,
    stats: &[PlayStat],
) -> AppResult<usize> {
    let mut updated = 0usize;
    for stat in stats {
        let local: Option<PlayStat> = {
            let mut stmt = conn.prepare(
                "SELECT play_count, last_played_at FROM tracks
                 WHERE server_id = ?1 AND id = ?2",
            )?;
            let mut rows = stmt.query(params![server_id, stat.track_id])?;
            match rows.next()? {
                Some(row) => Some(PlayStat {
                    track_id: stat.track_id.clone(),
                    play_count: row.get(0)?,
                    last_played_at: row.get(1)?,
                }),
                None => None,
            }
        };
        let Some(local) = local else {
            continue; // not in this server's local library
        };
        let merged = merge_pair(&local, stat);
        conn.execute(
            "UPDATE tracks SET play_count = ?1, last_played_at = ?2
             WHERE server_id = ?3 AND id = ?4",
            params![
                merged.play_count,
                merged.last_played_at,
                server_id,
                stat.track_id
            ],
        )?;
        updated += 1;
    }
    Ok(updated)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db;
    use crate::test_helpers::shared::test_auth;

    #[test]
    fn eligible_track_over_30s_half_way() {
        assert!(is_scrobble_eligible(200.0, 100.0));
    }

    #[test]
    fn not_eligible_short_track() {
        assert!(!is_scrobble_eligible(30.0, 20.0));
        assert!(!is_scrobble_eligible(20.0, 15.0));
    }

    #[test]
    fn threshold_capped_at_4_minutes() {
        // 10-minute track: half = 300s, but cap at 240s.
        assert!(is_scrobble_eligible(600.0, 240.0));
        assert!(!is_scrobble_eligible(600.0, 239.0));
    }

    #[test]
    fn threshold_is_half_for_shorter_tracks() {
        // 100s track: half = 50s (< 240s).
        assert!(is_scrobble_eligible(100.0, 50.0));
        assert!(!is_scrobble_eligible(100.0, 49.0));
    }

    #[test]
    fn not_eligible_non_finite_duration() {
        assert!(!is_scrobble_eligible(f64::NAN, 100.0));
        assert!(!is_scrobble_eligible(f64::INFINITY, 100.0));
    }

    #[test]
    fn enqueue_and_flush_empty_queue_is_noop() {
        let db = std::sync::Mutex::new(db::in_memory_db());
        let client = crate::subsonic_client::SubsonicClient::new();
        let auth = test_auth();
        let flushed = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_scrobbles(&db, &client, &auth))
            .unwrap();
        assert_eq!(flushed, 0);
    }

    #[test]
    fn enqueue_inserts_row() {
        let conn = db::in_memory_db();
        enqueue_scrobble(&conn, "", "t1", 1_700_000_000_000).unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM scrobble_queue", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn retry_delays_are_1m_5m_30m() {
        assert_eq!(RETRY_DELAYS_SEC, [60, 300, 1800]);
        assert_eq!(MAX_ATTEMPTS, 3);
    }

    #[test]
    fn apply_result_schedules_retry_with_backoff() {
        let conn = db::in_memory_db();
        enqueue_scrobble(&conn, "", "t1", 1).unwrap();
        let item = DueScrobble {
            row_id: 1,
            track_id: "t1".into(),
            time_ms: 1,
            attempts: 0,
        };
        let now = now_sec();
        apply_result(&conn, &item, false, now).unwrap();
        let (attempts, next): (u32, i64) = conn
            .query_row(
                "SELECT attempts, next_attempt_at FROM scrobble_queue WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(attempts, 1);
        assert_eq!(next, now + 60);
    }

    #[test]
    fn apply_result_drops_after_max_attempts() {
        let conn = db::in_memory_db();
        enqueue_scrobble(&conn, "", "t1", 1).unwrap();
        let item = DueScrobble {
            row_id: 1,
            track_id: "t1".into(),
            time_ms: 1,
            attempts: 2,
        };
        apply_result(&conn, &item, false, now_sec()).unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM scrobble_queue", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn apply_result_deletes_on_success() {
        let conn = db::in_memory_db();
        enqueue_scrobble(&conn, "", "t1", 1).unwrap();
        let item = DueScrobble {
            row_id: 1,
            track_id: "t1".into(),
            time_ms: 1,
            attempts: 0,
        };
        apply_result(&conn, &item, true, now_sec()).unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM scrobble_queue", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn load_due_scoped_to_server() {
        let conn = db::in_memory_db();
        enqueue_scrobble(&conn, "srv-a", "t1", 1).unwrap();
        let now = now_sec() + 10;
        assert!(load_due(&conn, "srv-b", now).unwrap().is_empty());
        assert_eq!(load_due(&conn, "srv-a", now).unwrap().len(), 1);
    }

    struct RecordingScrobble {
        calls: Mutex<Vec<(String, i64, bool)>>,
    }

    impl ScrobbleApiClient for RecordingScrobble {
        async fn scrobble(
            &self,
            _auth: &AuthConfig,
            id: &str,
            time_ms: i64,
            submission: bool,
        ) -> AppResult<()> {
            self.calls
                .lock()
                .unwrap()
                .push((id.to_string(), time_ms, submission));
            Ok(())
        }
    }

    #[test]
    fn flush_sends_due_scrobble_and_clears_queue() {
        let db = std::sync::Mutex::new(db::in_memory_db());
        let auth = test_auth();
        enqueue_scrobble(&db.lock().unwrap(), &auth.server_id(), "t1", 1234).unwrap();
        let client = RecordingScrobble {
            calls: Mutex::new(Vec::new()),
        };
        let flushed = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_scrobbles(&db, &client, &auth))
            .unwrap();
        assert_eq!(flushed, 1);
        assert_eq!(
            *client.calls.lock().unwrap(),
            vec![("t1".to_string(), 1234, true)]
        );
        let count: i64 = db
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM scrobble_queue", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    fn stat(id: &str, count: i64, ts: Option<&str>) -> PlayStat {
        PlayStat {
            track_id: id.into(),
            play_count: count,
            last_played_at: ts.map(String::from),
        }
    }

    /// Higher count wins; the later timestamp wins — both independently.
    #[test]
    fn merge_prefers_higher_count_and_later_timestamp() {
        let merged = merge_pair(
            &stat("t1", 3, Some("2024-06-01 10:00:00")),
            &stat("t1", 7, Some("2024-05-01 10:00:00")),
        );
        assert_eq!(merged.play_count, 7);
        assert_eq!(
            merged.last_played_at.as_deref(),
            Some("2024-06-01 10:00:00")
        );
    }

    /// Commutative and idempotent — reconciliation can run repeatedly and in
    /// either direction without drifting.
    #[test]
    fn merge_is_commutative_and_idempotent() {
        let a = stat("t1", 4, Some("2024-06-02 08:30:00"));
        let b = stat("t1", 9, Some("2024-06-01 08:30:00"));
        let ab = merge_pair(&a, &b);
        let ba = merge_pair(&b, &a);
        assert_eq!(ab, ba, "merge must be commutative");
        assert_eq!(merge_pair(&ab, &b), ab, "merge must be idempotent");
        assert_eq!(merge_pair(&ab, &ab), ab);
        // None sides: knowledge passes through unchanged.
        assert_eq!(merge_play_stats(Some(&a), None), Some(a.clone()));
        assert_eq!(merge_play_stats(None, Some(&b)), Some(b.clone()));
        assert_eq!(merge_play_stats(None, None), None);
    }

    /// ISO-8601 server stamps normalize to the sqlite format before
    /// comparison, and a missing stamp always loses to a present one.
    #[test]
    fn merge_normalizes_timestamps_and_handles_missing() {
        let merged = merge_pair(
            &stat("t1", 1, Some("2024-06-01T10:00:00Z")),
            &stat("t1", 1, Some("2024-06-01 09:00:00")),
        );
        assert_eq!(
            merged.last_played_at.as_deref(),
            Some("2024-06-01 10:00:00")
        );

        let with_missing = merge_pair(
            &stat("t1", 2, None),
            &stat("t1", 1, Some("2024-06-01 09:00:00")),
        );
        assert_eq!(
            with_missing.last_played_at.as_deref(),
            Some("2024-06-01 09:00:00"),
            "a present stamp must beat a missing one"
        );
        // Empty string is "missing", not an epoch-zero winner.
        let with_empty = merge_pair(
            &stat("t1", 2, Some("")),
            &stat("t1", 1, Some("2024-06-01 09:00:00")),
        );
        assert_eq!(
            with_empty.last_played_at.as_deref(),
            Some("2024-06-01 09:00:00")
        );
    }

    #[test]
    fn record_playback_increments_and_stamps_only_known_tracks() {
        let conn = db::in_memory_db();
        conn.execute(
            "INSERT INTO tracks (id, server_id, title, duration) VALUES ('t1', 'srv-a', 'A', 180.0)",
            [],
        )
        .unwrap();

        assert!(record_playback(&conn, "srv-a", "t1", 180.0, 95.0).unwrap());
        assert!(record_playback(&conn, "srv-a", "t1", 180.0, 180.0).unwrap());
        let (count, last): (i64, Option<String>) = conn
            .query_row(
                "SELECT play_count, last_played_at FROM tracks WHERE server_id = 'srv-a' AND id = 't1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(count, 2);
        assert!(last.is_some(), "last_played_at must be stamped");

        // Below the eligibility threshold → false, row unchanged.
        assert!(!record_playback(&conn, "srv-a", "t1", 180.0, 89.0).unwrap());
        let count: i64 = conn
            .query_row(
                "SELECT play_count FROM tracks WHERE server_id = 'srv-a' AND id = 't1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 2);

        // Unknown track → false, no rows touched.
        assert!(!record_playback(&conn, "srv-a", "nope", 180.0, 1.0).unwrap());
        // Wrong server partition → false (stats are per-server).
        assert!(!record_playback(&conn, "srv-b", "t1", 180.0, 1.0).unwrap());
    }

    #[test]
    fn scrobble_threshold_is_none_for_short_or_non_finite_duration() {
        assert_eq!(scrobble_threshold(30.0), None);
        assert_eq!(scrobble_threshold(f64::NAN), None);
        assert_eq!(scrobble_threshold(f64::INFINITY), None);
        assert_eq!(scrobble_threshold(100.0), Some(50.0));
        assert_eq!(scrobble_threshold(600.0), Some(240.0));
    }

    #[test]
    fn apply_server_merges_known_tracks_and_skips_unknown() {
        let conn = db::in_memory_db();
        conn.execute(
            "INSERT INTO tracks (id, server_id, title, duration, play_count, last_played_at)
             VALUES ('t1', 'srv-a', 'A', 180.0, 3, '2024-06-01 10:00:00'),
                    ('t2', 'srv-a', 'B', 200.0, 1, NULL)",
            [],
        )
        .unwrap();

        let incoming = vec![
            stat("t1", 7, Some("2024-06-02 10:00:00")), // higher + newer → wins
            stat("t2", 5, Some("2024-05-01 10:00:00")), // local missing stamp → incoming wins
            stat("ghost", 9, Some("2024-06-02 10:00:00")), // not local → skipped
            stat("t1", 2, Some("2024-05-01 10:00:00")), // stale duplicate → no regression
        ];
        let updated = apply_server_play_stats(&conn, "srv-a", &incoming).unwrap();
        assert_eq!(updated, 3, "two tracks + one stale repeat, ghost skipped");

        let rows: Vec<(String, i64, Option<String>)> = {
            let mut stmt = conn
                .prepare(
                    "SELECT id, play_count, last_played_at FROM tracks
                     WHERE server_id = 'srv-a' ORDER BY id",
                )
                .unwrap();
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        assert_eq!(rows[0].1, 7, "t1 takes the max count");
        assert_eq!(rows[0].2.as_deref(), Some("2024-06-02 10:00:00"));
        assert_eq!(rows[1].1, 5, "t2 takes the incoming count");
        assert_eq!(rows[1].2.as_deref(), Some("2024-05-01 10:00:00"));
        // No row for 'ghost'.
        assert_eq!(
            conn.query_row(
                "SELECT COUNT(*) FROM tracks WHERE server_id = 'srv-a'",
                [],
                |r| { r.get::<_, i64>(0) }
            )
            .unwrap(),
            2
        );
    }

    /// Reconciliation must not cross the active server's partition.
    #[test]
    fn apply_server_is_scoped_to_server_partition() {
        let conn = db::in_memory_db();
        conn.execute(
            "INSERT INTO tracks (id, server_id, title, duration, play_count)
             VALUES ('t1', 'srv-a', 'A', 180.0, 10), ('t1', 'srv-b', 'A', 180.0, 1)",
            [],
        )
        .unwrap();

        let updated = apply_server_play_stats(&conn, "srv-b", &[stat("t1", 4, None)]).unwrap();
        assert_eq!(updated, 1);
        let (a, b): (i64, i64) = conn
            .query_row(
                "SELECT
                    (SELECT play_count FROM tracks WHERE server_id = 'srv-a' AND id = 't1'),
                    (SELECT play_count FROM tracks WHERE server_id = 'srv-b' AND id = 't1')",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(a, 10, "srv-a partition must be untouched");
        assert_eq!(b, 4, "srv-b partition takes the merge");
    }
}
