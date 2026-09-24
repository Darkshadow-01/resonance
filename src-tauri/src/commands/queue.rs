use crate::db::DbState;
use crate::error::AppResult;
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

/// Persisted queue track — **never** contains a stream URL or credentials.
/// URLs are minted at play time by PlaybackRouter (TS) / `build_url` (Rust).
/// Unknown legacy fields (e.g. `url` from pre-0.1.0 rows) are ignored on deserialize.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct QueuedTrackDto {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub duration: f64,
    pub cover_art: Option<String>,
    pub starred: Option<String>,
}

#[tauri::command]
pub fn save_queue_state(
    db: State<'_, DbState>,
    track_json: String,
    queue_index: i32,
    shuffle: bool,
    repeat_mode: String,
) -> AppResult<()> {
    let conn = db
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    save_queue_state_inner(&conn, &track_json, queue_index, shuffle, &repeat_mode)
}

/// Pure function: persist queue state. Extracted for direct testability.
pub fn save_queue_state_inner(
    conn: &rusqlite::Connection,
    track_json: &str,
    queue_index: i32,
    shuffle: bool,
    repeat_mode: &str,
) -> AppResult<()> {
    let shuffle_int: i32 = if shuffle { 1 } else { 0 };

    conn.execute(
        "INSERT OR REPLACE INTO queue_state (id, track_json, queue_index, shuffle, repeat_mode, updated_at)
         VALUES (1, ?1, ?2, ?3, ?4, datetime('now'))",
        params![track_json, queue_index, shuffle_int, repeat_mode],
    )?;

    Ok(())
}

#[tauri::command]
pub fn load_queue_state(db: State<'_, DbState>) -> AppResult<Option<QueueStateDto>> {
    let conn = db
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    load_queue_state_inner(&conn)
}

/// Pure function: load queue state from DB. Extracted for direct testability.
pub fn load_queue_state_inner(conn: &rusqlite::Connection) -> AppResult<Option<QueueStateDto>> {
    let (track_json_opt, queue_index, shuffle_int, repeat_mode) = match conn.query_row(
        "SELECT track_json, queue_index, shuffle, repeat_mode FROM queue_state WHERE id = 1",
        [],
        |row| {
            let track_json: Option<String> = row.get(0)?;
            let queue_index: i32 = row.get(1)?;
            let shuffle_int: i32 = row.get(2)?;
            let repeat_mode: String = row.get(3)?;
            Ok((track_json, queue_index, shuffle_int, repeat_mode))
        },
    ) {
        Ok(tuple) => tuple,
        Err(rusqlite::Error::QueryReturnedNoRows) => return Ok(None),
        Err(e) => return Err(crate::error::AppError::Database(e.to_string())),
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

/// Removes tracks from queue JSON whose IDs no longer exist in the tracks table.
/// Returns the pruned JSON. Returns an error if the input is not valid JSON.
pub fn prune_stale_tracks(conn: &rusqlite::Connection, track_json: &str) -> AppResult<String> {
    let tracks: Vec<QueuedTrackDto> = serde_json::from_str(track_json)
        .map_err(|e| crate::error::AppError::Database(format!("Malformed queue JSON: {}", e)))?;

    if tracks.is_empty() {
        return Ok("[]".into());
    }

    let mut stmt = conn.prepare("SELECT id FROM tracks WHERE id = ?1")?;

    let pruned: Vec<QueuedTrackDto> = tracks
        .into_iter()
        .filter(|t| {
            stmt.query_row(params![t.id], |row| {
                let _: String = row.get(0)?;
                Ok(())
            })
            .is_ok()
        })
        .collect();

    Ok(serde_json::to_string(&pruned).unwrap_or_else(|_| "[]".into()))
}

#[tauri::command]
pub fn prune_stale_queue_state(db: State<'_, DbState>, track_json: String) -> AppResult<String> {
    let conn = db
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    prune_stale_tracks(&conn, &track_json)
}

/// One-shot migration: strip credential-bearing `url` fields from persisted queue JSON.
/// Safe to run on every open — no-ops when nothing to rewrite.
pub fn migrate_strip_queue_urls(conn: &rusqlite::Connection) -> AppResult<()> {
    let json: Option<String> = match conn.query_row(
        "SELECT track_json FROM queue_state WHERE id = 1",
        [],
        |row| row.get(0),
    ) {
        Ok(v) => v,
        Err(rusqlite::Error::QueryReturnedNoRows) => return Ok(()),
        Err(e) => return Err(crate::error::AppError::Database(e.to_string())),
    };

    let Some(raw) = json else { return Ok(()) };
    if raw.is_empty() || raw == "[]" {
        return Ok(());
    }

    // Legacy rows may embed full stream URLs with u/t/s — re-parse drops unknown `url`.
    let tracks: Vec<QueuedTrackDto> = serde_json::from_str(&raw)
        .map_err(|e| crate::error::AppError::Database(format!("Malformed queue JSON: {}", e)))?;

    let cleaned = serde_json::to_string(&tracks)
        .map_err(|e| crate::error::AppError::Database(e.to_string()))?;

    if cleaned != raw {
        conn.execute(
            "UPDATE queue_state SET track_json = ?1 WHERE id = 1",
            rusqlite::params![cleaned],
        )?;
        tracing::info!(target: "queue", "stripped credential URLs from persisted queue");
    }
    Ok(())
}

/// Returns the raw track_json string from queue_state, or None if no queue is saved.
#[tauri::command]
pub fn load_queue_track_json(db: State<'_, DbState>) -> AppResult<Option<String>> {
    let conn = db
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;

    let result = conn.query_row(
        "SELECT track_json FROM queue_state WHERE id = 1",
        [],
        |row| row.get(0),
    );

    match result {
        Ok(json) => Ok(json),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(crate::error::AppError::Database(e.to_string())),
    }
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

        save_queue_state_inner(&conn, &json, 1, true, "all").unwrap();
        let loaded = load_queue_state_inner(&conn).unwrap().unwrap();

        assert_eq!(loaded.index, 1);
        assert!(loaded.shuffle);
        assert_eq!(loaded.repeat_mode, "all");
        assert_eq!(loaded.tracks.len(), 2);
        assert_eq!(loaded.tracks[0].id, "t1");
        assert_eq!(loaded.tracks[1].id, "t2");
        // P0: persisted JSON must never contain stream URLs / tokens
        let raw: String = conn
            .query_row("SELECT track_json FROM queue_state WHERE id = 1", [], |r| {
                r.get(0)
            })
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
        let result = load_queue_state_inner(&conn).unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn save_upserts_single_row() {
        let conn = test_conn();
        let tracks_json = r#"[{"id":"t1","title":"T","artist":"A","duration":1.0,"cover_art":null,"starred":null}]"#;

        save_queue_state_inner(&conn, tracks_json, 0, false, "off").unwrap();
        let new_json = r#"[{"id":"t2","title":"T","artist":"A","duration":1.0,"cover_art":null,"starred":null}]"#;
        save_queue_state_inner(&conn, new_json, 2, true, "one").unwrap();

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM queue_state", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);

        let loaded = load_queue_state_inner(&conn).unwrap().unwrap();
        assert_eq!(loaded.index, 2);
        assert!(loaded.shuffle);
        assert_eq!(loaded.repeat_mode, "one");
        assert_eq!(loaded.tracks[0].id, "t2");
    }

    #[test]
    fn malformed_json_returns_error() {
        let conn = test_conn();
        save_queue_state_inner(&conn, "{invalid json", 0, false, "off").unwrap();
        let result = load_queue_state_inner(&conn);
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
        let result = prune_stale_tracks(&conn, json).unwrap();
        let parsed: Vec<QueuedTrackDto> = serde_json::from_str(&result).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "t1");
    }

    #[test]
    fn prune_removes_stale_tracks() {
        let conn = test_conn_with_tracks();
        let json = r#"[{"id":"t1","title":"A","artist":"X","duration":1.0,"cover_art":null,"starred":null},{"id":"t2","title":"B","artist":"Y","duration":2.0,"cover_art":null,"starred":null},{"id":"t3","title":"C","artist":"Z","duration":3.0,"cover_art":null,"starred":null}]"#;
        let result = prune_stale_tracks(&conn, json).unwrap();
        let parsed: Vec<QueuedTrackDto> = serde_json::from_str(&result).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].id, "t1");
        assert_eq!(parsed[1].id, "t3");
    }

    #[test]
    fn prune_empty_queue_returns_empty_array() {
        let conn = test_conn_with_tracks();
        let result = prune_stale_tracks(&conn, "[]").unwrap();
        assert_eq!(result, "[]");
    }

    #[test]
    fn prune_all_stale_returns_empty_array() {
        let conn = test_conn_with_tracks();
        let json = r#"[{"id":"t99","title":"X","artist":"Y","duration":1.0,"cover_art":null,"starred":null}]"#;
        let result = prune_stale_tracks(&conn, json).unwrap();
        assert_eq!(result, "[]");
    }

    #[test]
    fn prune_malformed_json_returns_error() {
        let conn = test_conn_with_tracks();
        let result = prune_stale_tracks(&conn, "{bad json");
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
        save_queue_state_inner(&conn, legacy, 0, false, "off").unwrap();

        migrate_strip_queue_urls(&conn).unwrap();

        let raw: String = conn
            .query_row("SELECT track_json FROM queue_state WHERE id = 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert!(!raw.contains("deadbeef"), "token must be gone: {raw}");
        assert!(!raw.contains("\"url\""), "url field must be gone: {raw}");
        assert!(!raw.contains("http"), "URL must be gone: {raw}");
        assert!(
            raw.contains("Paranoid Android"),
            "metadata must remain: {raw}"
        );

        let loaded = load_queue_state_inner(&conn).unwrap().unwrap();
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
}
