//! Ticket 17: local play counts, recent-plays shelf, and server
//! reconciliation.
//!
//! Play stats ride the `tracks` rows (`play_count`, `last_played_at`) —
//! per-server by construction and wiped with the library by
//! `wipe_all_data`. Timestamps are SQLite `datetime('now')` strings
//! (`YYYY-MM-DD HH:MM:SS`, UTC).

use crate::db::DbState;
use crate::error::AppResult;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tauri::State;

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
/// The play-count threshold is the FRONTEND's decision (mirroring
/// `is_scrobble_eligible`: duration > 30s && position >= min(50%, 240s)) —
/// the backend increments on command and only logs `duration`/`position` for
/// diagnosis. Returns false when the track is not in this server's local
/// library (nothing to stamp).
#[tauri::command]
pub async fn record_playback(
    db: State<'_, DbState>,
    track_id: String,
    duration: f64,
    position: f64,
) -> AppResult<bool> {
    let sid = db.active_server_id()?;
    let conn = db
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    record_playback_inner(&conn, &sid, &track_id, duration, position)
}

pub(crate) fn record_playback_inner(
    conn: &Connection,
    server_id: &str,
    track_id: &str,
    duration: f64,
    position: f64,
) -> AppResult<bool> {
    let changed = conn.execute(
        "UPDATE tracks
         SET play_count = play_count + 1, last_played_at = datetime('now')
         WHERE server_id = ?1 AND id = ?2",
        rusqlite::params![server_id, track_id],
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
#[tauri::command]
pub async fn apply_server_play_stats(
    db: State<'_, DbState>,
    stats: Vec<PlayStat>,
) -> AppResult<usize> {
    let sid = db.active_server_id()?;
    let conn = db
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    apply_server_play_stats_inner(&conn, &sid, &stats)
}

pub(crate) fn apply_server_play_stats_inner(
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
            let mut rows = stmt.query(rusqlite::params![server_id, stat.track_id])?;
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
            rusqlite::params![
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

        assert!(record_playback_inner(&conn, "srv-a", "t1", 180.0, 95.0).unwrap());
        assert!(record_playback_inner(&conn, "srv-a", "t1", 180.0, 180.0).unwrap());
        let (count, last): (i64, Option<String>) = conn
            .query_row(
                "SELECT play_count, last_played_at FROM tracks WHERE server_id = 'srv-a' AND id = 't1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(count, 2);
        assert!(last.is_some(), "last_played_at must be stamped");

        // Unknown track → false, no rows touched.
        assert!(!record_playback_inner(&conn, "srv-a", "nope", 180.0, 1.0).unwrap());
        // Wrong server partition → false (stats are per-server).
        assert!(!record_playback_inner(&conn, "srv-b", "t1", 180.0, 1.0).unwrap());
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
        let updated = apply_server_play_stats_inner(&conn, "srv-a", &incoming).unwrap();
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

        let updated =
            apply_server_play_stats_inner(&conn, "srv-b", &[stat("t1", 4, None)]).unwrap();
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
