use crate::db::DbState;
use crate::error::AppResult;
use std::sync::Mutex;

// The persisted queue's shape lives in the core, beside the migration that
// parses it; the queue state machine itself arrives with 3a-3.
pub use resonance_core::db::QueuedTrackDto;
// The migration lives in the core, beside the other migrations; this crate's
// queue tests exercise it.
#[cfg(test)]
use resonance_core::db::migrate_strip_queue_urls;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use tauri::State;

#[derive(Serialize, Deserialize, Debug)]
pub struct QueueStateDto {
    pub tracks: Vec<QueuedTrackDto>,
    pub index: i32,
    pub shuffle: bool,
    pub repeat_mode: String,
}

/// Persist queue state. Write → writer connection. Async (ticket 13): queue
/// autosave runs on every track change and used to block the main thread
/// behind the writer mutex.
#[tauri::command]
pub async fn save_queue_state(
    db: State<'_, DbState>,
    track_json: String,
    queue_index: i32,
    shuffle: bool,
    repeat_mode: String,
) -> AppResult<()> {
    save_queue_state_async(db.inner(), &track_json, queue_index, shuffle, &repeat_mode).await
}

/// Async core of [`save_queue_state`] — same body, `&DbState` instead of
/// `State` so tokio tests can drive the real command path.
pub async fn save_queue_state_async(
    db: &DbState,
    track_json: &str,
    queue_index: i32,
    shuffle: bool,
    repeat_mode: &str,
) -> AppResult<()> {
    let conn = db
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db.active_server_id()?;
    save_queue_state_inner(&conn, &sid, track_json, queue_index, shuffle, repeat_mode)
}

/// Pure function: persist queue state for one server. Extracted for direct
/// testability. `server_id` is the isolation key (PK of `queue_state`):
/// saving one server's queue can never touch another's.
pub fn save_queue_state_inner(
    conn: &rusqlite::Connection,
    server_id: &str,
    track_json: &str,
    queue_index: i32,
    shuffle: bool,
    repeat_mode: &str,
) -> AppResult<()> {
    let shuffle_int: i32 = if shuffle { 1 } else { 0 };

    conn.execute(
        "INSERT INTO queue_state (server_id, track_json, queue_index, shuffle, repeat_mode, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, datetime('now'))
         ON CONFLICT(server_id) DO UPDATE SET
            track_json = excluded.track_json,
            queue_index = excluded.queue_index,
            shuffle = excluded.shuffle,
            repeat_mode = excluded.repeat_mode,
            updated_at = excluded.updated_at",
        params![server_id, track_json, queue_index, shuffle_int, repeat_mode],
    )?;

    Ok(())
}

/// Restore queue state. Read → the read-only reader connection (WAL), so a
/// restore never waits behind an open write transaction (sync, wipe,
/// autosave) on the writer connection — ticket 13's core guarantee.
#[tauri::command]
pub async fn load_queue_state(db: State<'_, DbState>) -> AppResult<Option<QueueStateDto>> {
    load_queue_state_async(db.inner()).await
}

/// Async core of [`load_queue_state`] (see module note on the reader path).
pub async fn load_queue_state_async(db: &DbState) -> AppResult<Option<QueueStateDto>> {
    let conn = db
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db.active_server_id()?;
    load_queue_state_inner(&conn, &sid)
}

/// Pure function: load queue state from DB. Extracted for direct testability.
///
/// Reads are keyed purely by `server_id` (the PK). A server with no row of
/// its own may fall back to the legacy un-scoped row (`server_id = ''`)
/// left by pre-multi-server databases — but only for its own read, never
/// for another server's row. `backfill_legacy_server_id` adopts `''` rows
/// for the first authenticated server, so the fallback normally only
/// matters before that first auth.
pub fn load_queue_state_inner(
    conn: &rusqlite::Connection,
    server_id: &str,
) -> AppResult<Option<QueueStateDto>> {
    let (track_json_opt, queue_index, shuffle_int, repeat_mode) =
        match select_queue_row(conn, server_id)? {
            Some(tuple) => tuple,
            None => return Ok(None),
        };

    let tracks = track_json_opt
        .map(|json| {
            serde_json::from_str::<Vec<QueuedTrackDto>>(&json).map_err(|e| {
                crate::error::AppError::Database(format!("Malformed queue JSON: {}", e))
            })
        })
        .transpose()?
        .unwrap_or_default();

    Ok(Some(QueueStateDto {
        tracks,
        index: queue_index,
        shuffle: shuffle_int != 0,
        repeat_mode,
    }))
}

/// One queue_state row: (track_json, queue_index, shuffle, repeat_mode).
type QueueRow = (Option<String>, i32, i32, String);

/// One queue_state row, as `QueueRow`.
/// Falls back to the legacy `server_id = ''` row when this server has no
/// row of its own (see `load_queue_state_inner`).
fn select_queue_row(conn: &rusqlite::Connection, server_id: &str) -> AppResult<Option<QueueRow>> {
    const SQL: &str = "SELECT track_json, queue_index, shuffle, repeat_mode FROM queue_state WHERE server_id = ?1";
    let map = |row: &rusqlite::Row| {
        Ok((
            row.get::<_, Option<String>>(0)?,
            row.get::<_, i32>(1)?,
            row.get::<_, i32>(2)?,
            row.get::<_, String>(3)?,
        ))
    };
    match conn.query_row(SQL, [server_id], map) {
        Ok(tuple) => Ok(Some(tuple)),
        Err(rusqlite::Error::QueryReturnedNoRows) if !server_id.is_empty() => {
            match conn.query_row(SQL, [""], map) {
                Ok(tuple) => Ok(Some(tuple)),
                Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
                Err(e) => Err(crate::error::AppError::Database(e.to_string())),
            }
        }
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(crate::error::AppError::Database(e.to_string())),
    }
}

/// Removes tracks from queue JSON whose IDs no longer exist in the tracks table.
/// Returns the pruned JSON. Returns an error if the input is not valid JSON.
pub fn prune_stale_tracks(
    conn: &rusqlite::Connection,
    server_id: &str,
    track_json: &str,
) -> AppResult<String> {
    let tracks: Vec<QueuedTrackDto> = serde_json::from_str(track_json)
        .map_err(|e| crate::error::AppError::Database(format!("Malformed queue JSON: {}", e)))?;

    if tracks.is_empty() {
        return Ok("[]".into());
    }

    let mut stmt = conn.prepare("SELECT id FROM tracks WHERE server_id = ?1 AND id = ?2")?;

    let pruned: Vec<QueuedTrackDto> = tracks
        .into_iter()
        .filter(|t| {
            stmt.query_row(params![server_id, t.id], |row| {
                let _: String = row.get(0)?;
                Ok(())
            })
            .is_ok()
        })
        .collect();

    Ok(serde_json::to_string(&pruned).unwrap_or_else(|_| "[]".into()))
}

/// Prune queue JSON of track ids no longer in the library. Reads only →
/// reader connection (WAL).
#[tauri::command]
pub async fn prune_stale_queue_state(
    db: State<'_, DbState>,
    track_json: String,
) -> AppResult<String> {
    prune_stale_queue_state_async(db.inner(), &track_json).await
}

/// Async core of [`prune_stale_queue_state`].
pub async fn prune_stale_queue_state_async(db: &DbState, track_json: &str) -> AppResult<String> {
    let conn = db
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db.active_server_id()?;
    prune_stale_tracks(&conn, &sid, track_json)
}

/// Returns the raw track_json string from queue_state, or None if no queue is saved.
/// Legacy `server_id = ''` rows are a fallback for the active server only —
/// same read path as `load_queue_state_inner`, same reader connection as the
/// other queue restores (WAL).
#[tauri::command]
pub async fn load_queue_track_json(db: State<'_, DbState>) -> AppResult<Option<String>> {
    load_queue_track_json_async(db.inner()).await
}

/// Async core of [`load_queue_track_json`].
pub async fn load_queue_track_json_async(db: &DbState) -> AppResult<Option<String>> {
    let conn = db
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db.active_server_id()?;
    Ok(select_queue_row(&conn, &sid)?.and_then(|(track_json, ..)| track_json))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db;

    fn test_conn() -> rusqlite::Connection {
        db::in_memory_db()
    }

    #[test]
    fn save_and_load_queue_state() {
        let conn = test_conn();
        let tracks = vec![
            QueuedTrackDto {
                id: "t1".into(),
                title: "Song A".into(),
                artist: "Artist A".into(),
                duration: 180.0,
                cover_art: None,
                starred: None,
            },
            QueuedTrackDto {
                id: "t2".into(),
                title: "Song B".into(),
                artist: "Artist B".into(),
                duration: 240.0,
                cover_art: Some("art.jpg".into()),
                starred: Some("2024-01-01".into()),
            },
        ];
        let json = serde_json::to_string(&tracks).unwrap();

        save_queue_state_inner(&conn, "", &json, 1, true, "all").unwrap();
        let loaded = load_queue_state_inner(&conn, "").unwrap().unwrap();

        assert_eq!(loaded.index, 1);
        assert!(loaded.shuffle);
        assert_eq!(loaded.repeat_mode, "all");
        assert_eq!(loaded.tracks.len(), 2);
        assert_eq!(loaded.tracks[0].id, "t1");
        assert_eq!(loaded.tracks[1].id, "t2");
        // P0: persisted JSON must never contain stream URLs / tokens
        let raw: String = conn
            .query_row(
                "SELECT track_json FROM queue_state WHERE server_id = ''",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            !raw.contains("http"),
            "queue_state must not store URLs: {raw}"
        );
        assert!(
            !raw.contains("\"url\""),
            "queue_state must not store url field: {raw}"
        );
    }

    #[test]
    fn load_returns_none_when_empty() {
        let conn = test_conn();
        let result = load_queue_state_inner(&conn, "").unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn save_upserts_single_row() {
        let conn = test_conn();
        let tracks_json = r#"[{"id":"t1","title":"T","artist":"A","duration":1.0,"cover_art":null,"starred":null}]"#;

        save_queue_state_inner(&conn, "", tracks_json, 0, false, "off").unwrap();
        let new_json = r#"[{"id":"t2","title":"T","artist":"A","duration":1.0,"cover_art":null,"starred":null}]"#;
        save_queue_state_inner(&conn, "", new_json, 2, true, "one").unwrap();

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM queue_state", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);

        let loaded = load_queue_state_inner(&conn, "").unwrap().unwrap();
        assert_eq!(loaded.index, 2);
        assert!(loaded.shuffle);
        assert_eq!(loaded.repeat_mode, "one");
        assert_eq!(loaded.tracks[0].id, "t2");
    }

    #[test]
    fn malformed_json_returns_error() {
        let conn = test_conn();
        save_queue_state_inner(&conn, "", "{invalid json", 0, false, "off").unwrap();
        let result = load_queue_state_inner(&conn, "");
        assert!(result.is_err());
    }

    fn test_conn_with_tracks() -> rusqlite::Connection {
        let conn = test_conn();
        conn.execute(
            "INSERT INTO tracks (id, title, duration) VALUES ('t1', 'Song A', 180)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tracks (id, title, duration) VALUES ('t3', 'Song C', 200)",
            [],
        )
        .unwrap();
        conn
    }

    #[test]
    fn prune_keeps_valid_tracks() {
        let conn = test_conn_with_tracks();
        let json = r#"[{"id":"t1","title":"A","artist":"X","duration":1.0,"cover_art":null,"starred":null}]"#;
        let result = prune_stale_tracks(&conn, "", json).unwrap();
        let parsed: Vec<QueuedTrackDto> = serde_json::from_str(&result).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "t1");
    }

    #[test]
    fn prune_removes_stale_tracks() {
        let conn = test_conn_with_tracks();
        let json = r#"[{"id":"t1","title":"A","artist":"X","duration":1.0,"cover_art":null,"starred":null},{"id":"t2","title":"B","artist":"Y","duration":2.0,"cover_art":null,"starred":null},{"id":"t3","title":"C","artist":"Z","duration":3.0,"cover_art":null,"starred":null}]"#;
        let result = prune_stale_tracks(&conn, "", json).unwrap();
        let parsed: Vec<QueuedTrackDto> = serde_json::from_str(&result).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].id, "t1");
        assert_eq!(parsed[1].id, "t3");
    }

    #[test]
    fn prune_empty_queue_returns_empty_array() {
        let conn = test_conn_with_tracks();
        let result = prune_stale_tracks(&conn, "", "[]").unwrap();
        assert_eq!(result, "[]");
    }

    #[test]
    fn prune_all_stale_returns_empty_array() {
        let conn = test_conn_with_tracks();
        let json = r#"[{"id":"t99","title":"X","artist":"Y","duration":1.0,"cover_art":null,"starred":null}]"#;
        let result = prune_stale_tracks(&conn, "", json).unwrap();
        assert_eq!(result, "[]");
    }

    #[test]
    fn prune_malformed_json_returns_error() {
        let conn = test_conn_with_tracks();
        let result = prune_stale_tracks(&conn, "", "{bad json");
        assert!(result.is_err());
    }

    #[test]
    fn queue_state_vectors_deserialize_and_round_trip() {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let vectors_path = manifest.join("../test-vectors/queue-state.json");
        let raw = std::fs::read_to_string(&vectors_path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", vectors_path.display()));
        let vectors: Vec<serde_json::Value> = serde_json::from_str(&raw).unwrap();

        for (i, v) in vectors.iter().enumerate() {
            let tracks_value = &v["tracks"];
            let json_str = serde_json::to_string(tracks_value).unwrap();

            // Must deserialize without error
            let tracks: Vec<QueuedTrackDto> = serde_json::from_str(&json_str).unwrap_or_else(|e| {
                panic!(
                    "vector {} ({}) failed to deserialize: {e}",
                    i, v["description"]
                )
            });

            // Round-trip: serialize back and re-deserialize
            let re_serialized = serde_json::to_string(&tracks).unwrap();
            // P0: re-serialized queue must never reintroduce stream URL fields
            // (cover_art may legitimately be https — that is not a stream URL).
            assert!(
                !re_serialized.contains("\"url\"") && !re_serialized.contains("/rest/stream"),
                "vector {i} re-serialized with stream URL: {re_serialized}"
            );
            let round_tripped: Vec<QueuedTrackDto> = serde_json::from_str(&re_serialized).unwrap();

            assert_eq!(
                tracks.len(),
                round_tripped.len(),
                "vector {} ({}) length mismatch",
                i,
                v["description"]
            );

            for (j, (orig, rt)) in tracks.iter().zip(round_tripped.iter()).enumerate() {
                assert_eq!(orig.id, rt.id, "vector {i} track {j}: id mismatch");
                assert_eq!(orig.title, rt.title, "vector {i} track {j}: title mismatch");
                assert_eq!(
                    orig.artist, rt.artist,
                    "vector {i} track {j}: artist mismatch"
                );
                assert_eq!(
                    orig.duration, rt.duration,
                    "vector {i} track {j}: duration mismatch"
                );
                assert_eq!(
                    orig.cover_art, rt.cover_art,
                    "vector {i} track {j}: cover_art mismatch"
                );
                assert_eq!(
                    orig.starred, rt.starred,
                    "vector {i} track {j}: starred mismatch"
                );
            }
        }
    }

    #[test]
    fn migrate_strips_legacy_credential_urls() {
        let conn = test_conn();
        // Pre-fix row with full Subsonic auth query params (u/t/s)
        let legacy = r#"[{
            "id": "t1",
            "url": "https://music.example.com/rest/stream?id=t1&u=admin&t=deadbeef&s=salt123&v=1.16.1&c=resonance&f=json",
            "title": "Paranoid Android",
            "artist": "Radiohead",
            "duration": 382.0,
            "cover_art": null,
            "starred": null
        }]"#;
        save_queue_state_inner(&conn, "", legacy, 0, false, "off").unwrap();

        migrate_strip_queue_urls(&conn).unwrap();

        let raw: String = conn
            .query_row(
                "SELECT track_json FROM queue_state WHERE server_id = ''",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(!raw.contains("deadbeef"), "token must be gone: {raw}");
        assert!(!raw.contains("\"url\""), "url field must be gone: {raw}");
        assert!(!raw.contains("http"), "URL must be gone: {raw}");
        assert!(
            raw.contains("Paranoid Android"),
            "metadata must remain: {raw}"
        );

        let loaded = load_queue_state_inner(&conn, "").unwrap().unwrap();
        assert_eq!(loaded.tracks[0].id, "t1");
        assert_eq!(loaded.tracks[0].title, "Paranoid Android");
    }

    #[test]
    fn migrate_empty_db_is_noop() {
        let conn = test_conn();
        migrate_strip_queue_urls(&conn).unwrap();
    }

    #[test]
    fn dto_serialize_never_contains_url_or_auth_params() {
        let dto = QueuedTrackDto {
            id: "t1".into(),
            title: "Song".into(),
            artist: "Artist".into(),
            duration: 1.0,
            cover_art: None,
            starred: None,
        };
        let json = serde_json::to_string(&dto).unwrap();
        assert!(!json.contains("url"), "{json}");
        assert!(!json.contains("\"u\""), "{json}");
        assert!(!json.contains("\"t\""), "{json}");
        assert!(!json.contains("\"s\""), "{json}");
        assert!(!json.contains("http"), "{json}");
    }

    #[test]
    fn queue_state_scoped_per_server() {
        let conn = test_conn();
        save_queue_state_inner(&conn, "srv-a", "[]", 0, false, "off").unwrap();
        // Another server must not see srv-a's queue
        assert!(load_queue_state_inner(&conn, "srv-b").unwrap().is_none());
        // Owner does
        let loaded = load_queue_state_inner(&conn, "srv-a").unwrap().unwrap();
        assert_eq!(loaded.index, 0);
    }

    /// Ticket 03: saving server B's queue must leave server A's row untouched,
    /// and restoring A must return exactly what A saved (previously the single
    /// `id = 1` row meant B's save overwrote A's).
    #[test]
    fn cross_server_saves_do_not_overwrite_each_other() {
        let conn = test_conn();
        let a_json = r#"[{"id":"a1","title":"A1","artist":"X","duration":1.0,"cover_art":null,"starred":null},{"id":"a2","title":"A2","artist":"X","duration":2.0,"cover_art":null,"starred":null}]"#;
        let b_json = r#"[{"id":"b1","title":"B1","artist":"Y","duration":3.0,"cover_art":null,"starred":null}]"#;

        save_queue_state_inner(&conn, "srv-a", a_json, 1, true, "all").unwrap();
        save_queue_state_inner(&conn, "srv-b", b_json, 0, false, "one").unwrap();

        // Restore A == what A saved (not B's queue).
        let a = load_queue_state_inner(&conn, "srv-a").unwrap().unwrap();
        assert_eq!(a.tracks.len(), 2);
        assert_eq!(a.tracks[0].id, "a1");
        assert_eq!(a.tracks[1].id, "a2");
        assert_eq!(a.index, 1);
        assert!(a.shuffle);
        assert_eq!(a.repeat_mode, "all");

        // Restore B == what B saved.
        let b = load_queue_state_inner(&conn, "srv-b").unwrap().unwrap();
        assert_eq!(b.tracks.len(), 1);
        assert_eq!(b.tracks[0].id, "b1");
        assert_eq!(b.index, 0);
        assert!(!b.shuffle);
        assert_eq!(b.repeat_mode, "one");

        // Saving B again must not disturb A either.
        save_queue_state_inner(&conn, "srv-b", "[]", 5, true, "off").unwrap();
        let a = load_queue_state_inner(&conn, "srv-a").unwrap().unwrap();
        assert_eq!(a.tracks.len(), 2);
        assert_eq!(a.index, 1);

        // One row per server — no shared global row remains.
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM queue_state", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 2);
    }

    /// Restore reads only the active server's row: switching servers switches
    /// the queue, and switching back returns the original.
    #[test]
    fn restore_reads_only_the_active_server() {
        let conn = test_conn();
        save_queue_state_inner(&conn, "srv-a", r#"[{"id":"a1","title":"A","artist":"X","duration":1.0,"cover_art":null,"starred":null}]"#, 0, false, "off").unwrap();
        save_queue_state_inner(&conn, "srv-b", r#"[{"id":"b1","title":"B","artist":"Y","duration":1.0,"cover_art":null,"starred":null}]"#, 0, false, "off").unwrap();

        // Active server = A.
        let active = "srv-a";
        let restored = load_queue_state_inner(&conn, active).unwrap().unwrap();
        assert_eq!(restored.tracks[0].id, "a1");

        // Switch to B: only B's queue is visible.
        let active = "srv-b";
        let restored = load_queue_state_inner(&conn, active).unwrap().unwrap();
        assert_eq!(restored.tracks[0].id, "b1");

        // Switch back to A: original intact.
        let active = "srv-a";
        let restored = load_queue_state_inner(&conn, active).unwrap().unwrap();
        assert_eq!(restored.tracks[0].id, "a1");
    }

    /// Legacy pre-multi-server rows (`server_id = ''`) are readable as a
    /// fallback by an active server that has no row of its own, but a row the
    /// server saved itself always wins over the fallback.
    #[test]
    fn legacy_unscoped_row_is_read_fallback_only() {
        let conn = test_conn();
        conn.execute(
            "INSERT INTO queue_state (server_id, track_json, queue_index, shuffle, repeat_mode, updated_at)
             VALUES ('', '[{\"id\":\"old\",\"title\":\"Old\",\"artist\":\"X\",\"duration\":1.0,\"cover_art\":null,\"starred\":null}]', 4, 0, 'one', 'now')",
            [],
        )
        .unwrap();

        // No row for srv-a yet → legacy '' row is the fallback.
        let loaded = load_queue_state_inner(&conn, "srv-a").unwrap().unwrap();
        assert_eq!(loaded.tracks[0].id, "old");
        assert_eq!(loaded.index, 4);
        assert_eq!(loaded.repeat_mode, "one");

        // Once srv-a saves its own queue, its row wins over the fallback.
        save_queue_state_inner(&conn, "srv-a", "[]", 0, false, "off").unwrap();
        let loaded = load_queue_state_inner(&conn, "srv-a").unwrap().unwrap();
        assert!(loaded.tracks.is_empty());
        assert_eq!(loaded.index, 0);
    }

    /// Ticket 03 evidence: the per-server lookup must ride the PRIMARY KEY,
    /// not a table scan (EXPLAIN QUERY PLAN output asserted).
    #[test]
    fn queue_state_lookup_by_server_id_uses_primary_key() {
        let conn = test_conn();
        conn.execute(
            "INSERT INTO queue_state (server_id, track_json, queue_index, updated_at)
             VALUES ('srv-a', '[]', 0, 'now')",
            [],
        )
        .unwrap();

        let mut stmt = conn
            .prepare(
                "EXPLAIN QUERY PLAN
                 SELECT track_json, queue_index, shuffle, repeat_mode
                 FROM queue_state WHERE server_id = ?1",
            )
            .unwrap();
        let plan: Vec<String> = stmt
            .query_map(["srv-a"], |row| row.get::<_, String>(3))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();

        // sqlite_autoindex_queue_state_1 is the implicit index backing
        // PRIMARY KEY (server_id); a SCAN would mean the PK is not used.
        assert!(
            plan.iter().any(|p| p.contains(
                "SEARCH queue_state USING INDEX sqlite_autoindex_queue_state_1 (server_id=?)"
            )),
            "queue_state server_id lookup must use the PK index, plan: {plan:?}"
        );
        assert!(
            !plan.iter().any(|p| p.contains("SCAN")),
            "queue_state server_id lookup must not scan, plan: {plan:?}"
        );
    }

    /// Ticket 13 AC: a queue READ succeeds on a separate reader connection
    /// while a write transaction is open (uncommitted) on the writer — the
    /// exact shape of a restore racing a sync/autosave write. The uncommitted
    /// write stays invisible (read committed).
    #[test]
    fn queue_read_succeeds_while_write_txn_held_on_other_connection() {
        let dir = std::env::temp_dir().join(format!("resonance_q13_raw_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("q.sqlite");

        let writer = rusqlite::Connection::open(&path).unwrap();
        writer
            .execute_batch(
                "PRAGMA foreign_keys = ON;
                 PRAGMA secure_delete = ON;
                 PRAGMA journal_mode = WAL;",
            )
            .unwrap();
        writer.execute_batch(db::SCHEMA).unwrap();
        let tracks = vec![QueuedTrackDto {
            id: "t1".into(),
            title: "Song A".into(),
            artist: "Artist A".into(),
            duration: 180.0,
            cover_art: None,
            starred: None,
        }];
        let json = serde_json::to_string(&tracks).unwrap();
        save_queue_state_inner(&writer, "srv-a", &json, 0, false, "off").unwrap();

        // Hold an OPEN write transaction (uncommitted) on the writer.
        writer.execute_batch("BEGIN IMMEDIATE").unwrap();
        writer
            .execute(
                "INSERT INTO queue_state (server_id, track_json, queue_index, updated_at)
                 VALUES ('srv-b', '[]', 7, 'now')",
                [],
            )
            .unwrap();

        // The reader must not block on that writer transaction…
        let reader = rusqlite::Connection::open_with_flags(
            &path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
        )
        .unwrap();
        // …and must see the last committed state.
        let loaded = load_queue_state_inner(&reader, "srv-a").unwrap().unwrap();
        assert_eq!(loaded.tracks.len(), 1);
        assert_eq!(loaded.tracks[0].id, "t1");
        // The uncommitted write is invisible.
        assert!(load_queue_state_inner(&reader, "srv-b").unwrap().is_none());

        writer.execute_batch("COMMIT").unwrap();
        drop(reader);
        drop(writer);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Ticket 13 AC at the DbState level: the async restore command path
    /// completes while an open write transaction sits on the writer AND the
    /// writer mutex is held — restore rides the reader and never queues
    /// behind the writer (this test would time out if it did).
    #[tokio::test]
    // The point of this test IS holding the writer guard across the restore's
    // await — that's the contention scenario; the restore must not need it.
    #[allow(clippy::await_holding_lock)]
    async fn restore_never_waits_behind_open_write_transaction() {
        let dir = std::env::temp_dir().join(format!("resonance_q13_db_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("q.sqlite");
        let db = db::init_db_at(path).unwrap();
        db.set_active_server_id("srv-a").unwrap();

        let tracks = vec![QueuedTrackDto {
            id: "t1".into(),
            title: "Song A".into(),
            artist: "Artist A".into(),
            duration: 180.0,
            cover_art: None,
            starred: None,
        }];
        let json = serde_json::to_string(&tracks).unwrap();
        save_queue_state_async(&db, &json, 2, true, "all")
            .await
            .unwrap();

        // Writer mutex held with an OPEN (uncommitted) write transaction.
        let guard = db.conn.lock().unwrap();
        guard.execute_batch("BEGIN IMMEDIATE").unwrap();
        guard
            .execute(
                "INSERT INTO sync_state (server_id, key, value)
                 VALUES ('srv-a', 'last_sync_ts', '1')",
                [],
            )
            .unwrap();

        let restored = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            load_queue_state_async(&db),
        )
        .await
        .expect("queue restore blocked behind open write transaction")
        .unwrap()
        .unwrap();
        assert_eq!(restored.index, 2);
        assert!(restored.shuffle);
        assert_eq!(restored.repeat_mode, "all");
        assert_eq!(restored.tracks[0].id, "t1");

        guard.execute_batch("COMMIT").unwrap();
        drop(guard);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Ticket 13: async command cores round-trip save → track_json → restore
    /// → prune against a real file-backed DbState, in tokio tests.
    #[tokio::test]
    async fn queue_command_async_cores_roundtrip() {
        let dir = std::env::temp_dir().join(format!("resonance_q13_smoke_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("q.sqlite");
        let db = db::init_db_at(path).unwrap();
        db.set_active_server_id("srv-a").unwrap();

        // Seed one surviving + one stale track so prune has work to do.
        db.conn
            .lock()
            .unwrap()
            .execute(
                "INSERT INTO tracks (id, server_id, title, artist, duration)
                 VALUES ('t1', 'srv-a', 'A', 'X', 180.0)",
                [],
            )
            .unwrap();

        let tracks = vec![
            QueuedTrackDto {
                id: "t1".into(),
                title: "A".into(),
                artist: "X".into(),
                duration: 180.0,
                cover_art: None,
                starred: None,
            },
            QueuedTrackDto {
                id: "gone".into(),
                title: "G".into(),
                artist: "X".into(),
                duration: 100.0,
                cover_art: None,
                starred: None,
            },
        ];
        let json = serde_json::to_string(&tracks).unwrap();

        save_queue_state_async(&db, &json, 1, false, "one")
            .await
            .unwrap();

        let raw = load_queue_track_json_async(&db).await.unwrap().unwrap();
        assert!(raw.contains("\"t1\""));

        let restored = load_queue_state_async(&db).await.unwrap().unwrap();
        assert_eq!(restored.index, 1);
        assert_eq!(restored.repeat_mode, "one");
        assert_eq!(restored.tracks.len(), 2);

        let pruned = prune_stale_queue_state_async(&db, &json).await.unwrap();
        assert!(pruned.contains("t1"), "surviving track must stay: {pruned}");
        assert!(
            !pruned.contains("gone"),
            "stale track must be pruned: {pruned}"
        );

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// ---------------------------------------------------------------------------
// The live queue
// ---------------------------------------------------------------------------
//
// The rules live in the core (`resonance_core::queue::Queue`); this holds the
// value and the commands that change it. The webview asks the shell, the shell
// asks the core, and the core answers — so the webview keeps no second copy
// of the rules (ADR-0011).
//
// Every command answers with the queue's **snapshot**: what a shell renders.
// The core never pushes, so the answer is the only way the webview learns
// what changed.

/// The queue that is live in this process.
#[derive(Default)]
pub struct LiveQueue {
    queue: Mutex<resonance_core::queue::Queue>,
}

impl LiveQueue {
    /// The queue, as it is right now.
    pub fn snapshot(&self) -> QueueSnapshot {
        self.lock().snapshot()
    }

    /// Play a track, with `tracks` as the playing order.
    pub fn play_track(&self, track: &QueuedTrack, tracks: &[QueuedTrack]) -> QueueOutcome {
        let mut guard = self.lock();
        guard.play_track(track, tracks);
        QueueOutcome::stayed(guard.snapshot())
    }

    /// The next track, advancing the cursor.
    pub fn next(&self) -> QueueOutcome {
        let mut guard = self.lock();
        guard.advance()
    }

    /// The previous track, moving the cursor back.
    pub fn previous(&self) -> QueueOutcome {
        let mut guard = self.lock();
        guard.retreat()
    }

    /// Turn shuffle on or off.
    pub fn toggle_shuffle(&self) -> QueueOutcome {
        let mut guard = self.lock();
        guard.toggle_shuffle();
        QueueOutcome::stayed(guard.snapshot())
    }

    /// Cycle repeat: off → all → one → off.
    pub fn toggle_repeat(&self) -> QueueOutcome {
        let mut guard = self.lock();
        guard.toggle_repeat();
        QueueOutcome::stayed(guard.snapshot())
    }

    /// Remove the track at `index`.
    pub fn remove(&self, index: usize) -> QueueOutcome {
        let mut guard = self.lock();
        guard.remove(index);
        QueueOutcome::stayed(guard.snapshot())
    }

    /// Add a track to the end.
    pub fn add(&self, track: QueuedTrack) -> QueueOutcome {
        let mut guard = self.lock();
        guard.add(track);
        QueueOutcome::stayed(guard.snapshot())
    }

    /// Move the cursor to `index`.
    pub fn jump_to(&self, index: usize) -> QueueOutcome {
        let mut guard = self.lock();
        guard.jump(index)
    }

    /// Move a track from one place in the queue to another.
    pub fn move_track(&self, from: usize, to: usize) -> QueueOutcome {
        let mut guard = self.lock();
        guard.move_track(from, to);
        QueueOutcome::stayed(guard.snapshot())
    }

    /// Empty the queue.
    pub fn clear(&self) -> QueueOutcome {
        let mut guard = self.lock();
        guard.clear();
        QueueOutcome::stayed(guard.snapshot())
    }

    /// Adopt a persisted queue.
    pub fn restore(
        &self,
        tracks: Vec<QueuedTrack>,
        index: usize,
        shuffle: bool,
        repeat: RepeatMode,
    ) -> QueueOutcome {
        let mut guard = self.lock();
        guard.restore(tracks, index, shuffle, repeat);
        QueueOutcome::stayed(guard.snapshot())
    }

    /// The lock, without the poisoning panic: a queue that lost its lock is
    /// still readable, and a player that has crashed is worse than a player
    /// that has lost its queue.
    fn lock(&self) -> std::sync::MutexGuard<'_, resonance_core::queue::Queue> {
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The queue's snapshot — what a shell renders.
pub use resonance_core::queue::QueueSnapshot;

/// What a queue operation did.
pub use resonance_core::queue::QueueOutcome;

/// One track in the queue.
pub use resonance_core::queue::QueuedTrack;

/// What happens at the end of the queue.
pub use resonance_core::queue::RepeatMode;

/// The queue as it is right now.
#[tauri::command]
pub fn queue_state(queue: State<'_, LiveQueue>) -> QueueSnapshot {
    queue.snapshot()
}

/// Play a track, with `tracks` as the playing order.
#[tauri::command]
pub fn queue_play_track(
    queue: State<'_, LiveQueue>,
    track: QueuedTrack,
    tracks: Vec<QueuedTrack>,
) -> QueueOutcome {
    queue.play_track(&track, &tracks)
}

/// The next track, advancing the cursor.
#[tauri::command]
pub fn queue_next(queue: State<'_, LiveQueue>) -> QueueOutcome {
    queue.next()
}

/// The previous track, moving the cursor back.
#[tauri::command]
pub fn queue_previous(queue: State<'_, LiveQueue>) -> QueueOutcome {
    queue.previous()
}

/// Turn shuffle on or off.
#[tauri::command]
pub fn queue_toggle_shuffle(queue: State<'_, LiveQueue>) -> QueueOutcome {
    queue.toggle_shuffle()
}

/// Cycle repeat: off → all → one → off.
#[tauri::command]
pub fn queue_toggle_repeat(queue: State<'_, LiveQueue>) -> QueueOutcome {
    queue.toggle_repeat()
}

/// Remove the track at `index`.
#[tauri::command]
pub fn queue_remove(queue: State<'_, LiveQueue>, index: usize) -> QueueOutcome {
    queue.remove(index)
}

/// Add a track to the end.
#[tauri::command]
pub fn queue_add(queue: State<'_, LiveQueue>, track: QueuedTrack) -> QueueOutcome {
    queue.add(track)
}

/// Move the cursor to `index`.
#[tauri::command]
pub fn queue_jump_to(queue: State<'_, LiveQueue>, index: usize) -> QueueOutcome {
    queue.jump_to(index)
}

/// Move a track from one place in the queue to another.
#[tauri::command]
pub fn queue_move(queue: State<'_, LiveQueue>, from: usize, to: usize) -> QueueOutcome {
    queue.move_track(from, to)
}

/// Empty the queue.
#[tauri::command]
pub fn queue_clear(queue: State<'_, LiveQueue>) -> QueueOutcome {
    queue.clear()
}

/// Adopt a persisted queue.
#[tauri::command]
pub fn queue_restore(
    queue: State<'_, LiveQueue>,
    tracks: Vec<QueuedTrack>,
    index: usize,
    shuffle: bool,
    repeat: RepeatMode,
) -> QueueOutcome {
    queue.restore(tracks, index, shuffle, repeat)
}

/// Decide which saved queue the player restores.
///
/// Pure: the webview still loads the local row and the server queue itself,
/// so this is one IPC after those two loads and adds no I/O or failure mode
/// of its own.
#[tauri::command]
pub fn queue_adopt(
    local: Option<resonance_core::player::PersistedQueue>,
    server: Option<resonance_core::player::ServerQueue>,
) -> Option<resonance_core::player::AdoptedQueue> {
    resonance_core::player::adopt_queue_state(local, server)
}

// ---------------------------------------------------------------------------
// The ReplayGain decision
// ---------------------------------------------------------------------------
//
// The *rule* — which tag the mode picks, and what a missing tag means — is
// the core's (`resonance_core::audio::dsp::select_gain`). The mode is the
// listener's preference, so it travels with the question.
//
// This is the webview's side of that: it asks the core, and the core answers.
// A rule that lives in two places is a rule that drifts, and the webview's
// copy of this one was about to become the third.

/// The ReplayGain decision for a track's tags.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct ReplayGainDecisionDto {
    pub gain_db: f32,
    pub preamp_db: f32,
    pub peak: Option<f32>,
    pub prevent_clip: bool,
    pub linear_gain: f64,
}

/// Which ReplayGain tags to normalise with.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ReplayGainModeDto {
    Off,
    Track,
    Album,
}

impl From<ReplayGainModeDto> for resonance_core::ReplayGainMode {
    fn from(mode: ReplayGainModeDto) -> Self {
        match mode {
            ReplayGainModeDto::Off => resonance_core::ReplayGainMode::Off,
            ReplayGainModeDto::Track => resonance_core::ReplayGainMode::Track,
            ReplayGainModeDto::Album => resonance_core::ReplayGainMode::Album,
        }
    }
}

/// The ReplayGain decision for a track, in the given mode.
///
/// The **id** travels with the question, not the tags: the core reads the
/// track's own row, so the answer is the core's own — a caller cannot ask
/// about a track with tags that are not the server's.
///
/// A track the local store does not know has no tags, and no tags means no
/// gain: the identity, and the track plays as it is.
#[tauri::command]
pub async fn replay_gain_decision(
    db: State<'_, DbState>,
    track_id: String,
    mode: ReplayGainModeDto,
) -> AppResult<ReplayGainDecisionDto> {
    let tags = crate::queries::get_track_replay_gain_tags(track_id, db.inner())
        .await?
        .unwrap_or_default();
    let decision = resonance_core::ReplayGainDecision::for_tags(mode.into(), &tags);
    Ok(ReplayGainDecisionDto {
        gain_db: decision.gain_db,
        preamp_db: decision.preamp_db,
        peak: decision.peak,
        prevent_clip: decision.prevent_clip,
        linear_gain: decision.linear_gain,
    })
}

// ---------------------------------------------------------------------------
// The playback failure decision
// ---------------------------------------------------------------------------
//
// The *rule* — which cause a failure is, and what the player does about it —
// is the core's (`resonance_core::playback_error`). The mode-like inputs
// travel with the question: whether the machine is offline, and what has
// already been tried for this track.
//
// The answer is the whole decision, so a shell cannot pick a different
// policy: the cause, the action to take, and the fixed copy to show.

/// What the player should do about a failure, and what to tell the listener.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PlaybackDecision {
    /// Why the playback failed.
    pub cause: resonance_core::PlaybackCause,
    /// What the player does about it.
    pub action: resonance_core::PlaybackAction,
    /// The fixed copy for the cause — never the failure's own text.
    pub copy: String,
}

/// Decide what to do about a playback failure.
///
/// `offline` is the machine's view of the network, which only the caller
/// knows. `retried` and `transcoded` say what has already been tried for
/// this track, so a retryable cause retries **once**.
#[tauri::command]
pub fn classify_playback_failure(
    failure: resonance_core::PlaybackFailure,
    offline: bool,
    retried: bool,
    transcoded: bool,
) -> PlaybackDecision {
    let cause = resonance_core::classify(&failure, offline);
    let context = resonance_core::PlaybackContext {
        retried,
        transcoded,
        offline,
    };
    PlaybackDecision {
        cause,
        action: cause.action(context),
        copy: cause.copy().to_string(),
    }
}
