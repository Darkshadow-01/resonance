use crate::auth::AuthState;
use crate::db::DbState;
use crate::error::AppResult;
use crate::subsonic_client::{AuthConfig, ScrobbleApiClient, SubsonicClient};
use rusqlite::params;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::State;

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

/// Last.fm eligibility: track > 30s, position ≥ min(half, 240s).
pub fn is_scrobble_eligible(duration_sec: f64, position_sec: f64) -> bool {
    if !duration_sec.is_finite() || duration_sec <= 30.0 {
        return false;
    }
    let threshold = (duration_sec * 0.5).min(240.0);
    position_sec >= threshold
}

/// Enqueue a scrobble for reliable delivery (survives offline / network failure).
pub fn enqueue_scrobble(
    conn: &rusqlite::Connection,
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
    row_id: i64,
    track_id: String,
    time_ms: i64,
    attempts: u32,
}

/// Read due scrobbles without holding the lock across await.
fn load_due(conn: &rusqlite::Connection, server_id: &str, now: i64) -> AppResult<Vec<DueScrobble>> {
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
fn apply_result(
    conn: &rusqlite::Connection,
    item: &DueScrobble,
    ok: bool,
    now: i64,
) -> AppResult<()> {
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
pub async fn flush_scrobbles_inner(
    db: &std::sync::Mutex<rusqlite::Connection>,
    client: &SubsonicClient,
    auth: &AuthConfig,
) -> AppResult<u32> {
    let now = now_sec();
    let sid = auth.server_id();
    let due = {
        let conn = db
            .lock()
            .map_err(|e| crate::error::AppError::System(e.to_string()))?;
        load_due(&conn, &sid, now)?
    };

    let mut flushed = 0u32;
    for item in due {
        // Network call with no DB lock held.
        let ok = client
            .scrobble(auth, &item.track_id, item.time_ms, true)
            .await
            .is_ok();
        let conn = db
            .lock()
            .map_err(|e| crate::error::AppError::System(e.to_string()))?;
        apply_result(&conn, &item, ok, now)?;
        if ok {
            flushed += 1;
        }
    }
    Ok(flushed)
}

/// Now Playing notification (submission=false). Not queued — non-critical.
#[tauri::command]
pub async fn now_playing(
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
    track_id: String,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    // Best-effort; ignore failure (do not retry now-playing).
    let _ = client.scrobble(&auth, &track_id, now_ms(), false).await;
    Ok(())
}

/// Enqueue a scrobble and immediately attempt a flush.
#[tauri::command]
pub async fn submit_scrobble(
    db: State<'_, DbState>,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
    track_id: String,
    time_ms: i64,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    {
        let conn = db
            .conn
            .lock()
            .map_err(|e| crate::error::AppError::System(e.to_string()))?;
        enqueue_scrobble(&conn, &auth.server_id(), &track_id, time_ms)?;
    }
    let _ = flush_scrobbles_inner(&db.conn, &client, &auth).await;
    Ok(())
}

/// Flush due scrobbles (call on startup / periodically).
#[tauri::command]
pub async fn flush_scrobbles(
    db: State<'_, DbState>,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    let _ = flush_scrobbles_inner(&db.conn, &client, &auth).await;
    Ok(())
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
        let client = SubsonicClient::new();
        let auth = test_auth();
        let flushed = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_scrobbles_inner(&db, &client, &auth))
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
}
