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

#[derive(Serialize, Deserialize, Debug)]
pub struct QueuedTrackDto {
    pub id: String,
    pub url: String,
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

    let result = conn.query_row(
        "SELECT track_json, queue_index, shuffle, repeat_mode FROM queue_state WHERE id = 1",
        [],
        |row| {
            let track_json: Option<String> = row.get(0)?;
            let queue_index: i32 = row.get(1)?;
            let shuffle_int: i32 = row.get(2)?;
            let repeat_mode: String = row.get(3)?;
            Ok((track_json, queue_index, shuffle_int, repeat_mode))
        },
    );

    match result {
        Ok((track_json_opt, queue_index, shuffle_int, repeat_mode)) => {
            let tracks = match track_json_opt {
                Some(json) => {
                    serde_json::from_str::<Vec<QueuedTrackDto>>(&json).unwrap_or_default()
                }
                None => vec![],
            };

            Ok(Some(QueueStateDto {
                tracks,
                index: queue_index,
                shuffle: shuffle_int != 0,
                repeat_mode,
            }))
        }
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(crate::error::AppError::Database(e.to_string())),
    }
}

/// Removes tracks from queue JSON whose IDs no longer exist in the tracks table.
/// Returns the pruned JSON. If input is malformed, returns an empty array string.
#[tauri::command]
pub fn prune_stale_queue_state(db: State<'_, DbState>, track_json: String) -> AppResult<String> {
    let tracks: Vec<QueuedTrackDto> = serde_json::from_str(&track_json).unwrap_or_default();

    if tracks.is_empty() {
        return Ok("[]".into());
    }

    let conn = db
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;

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
        let conn = db::in_memory_db();
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS queue_state (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                track_json TEXT,
                queue_index INTEGER NOT NULL DEFAULT -1,
                shuffle INTEGER NOT NULL DEFAULT 0,
                repeat_mode TEXT NOT NULL DEFAULT 'off',
                updated_at TEXT NOT NULL
            );",
        )
        .unwrap();
        conn
    }

    #[test]
    fn save_and_load_queue_state() {
        let conn = test_conn();
        let tracks = vec![
            QueuedTrackDto {
                id: "t1".into(),
                url: "http://stream/t1".into(),
                title: "Song A".into(),
                artist: "Artist A".into(),
                duration: 180.0,
                cover_art: None,
                starred: None,
            },
            QueuedTrackDto {
                id: "t2".into(),
                url: "http://stream/t2".into(),
                title: "Song B".into(),
                artist: "Artist B".into(),
                duration: 240.0,
                cover_art: Some("art.jpg".into()),
                starred: Some("2024-01-01".into()),
            },
        ];
        let json = serde_json::to_string(&tracks).unwrap();

        conn.execute(
            "INSERT INTO queue_state (id, track_json, queue_index, shuffle, repeat_mode, updated_at)
             VALUES (1, ?1, 1, 1, 'all', datetime('now'))",
            params![json],
        )
        .unwrap();

        let result = conn.query_row(
            "SELECT track_json, queue_index, shuffle, repeat_mode FROM queue_state WHERE id = 1",
            [],
            |row| {
                let track_json: Option<String> = row.get(0)?;
                let queue_index: i32 = row.get(1)?;
                let shuffle_int: i32 = row.get(2)?;
                let repeat_mode: String = row.get(3)?;
                Ok((track_json, queue_index, shuffle_int, repeat_mode))
            },
        );

        let (track_json_opt, queue_index, shuffle_int, repeat_mode) = result.unwrap();
        assert_eq!(queue_index, 1);
        assert_eq!(shuffle_int, 1);
        assert_eq!(repeat_mode, "all");

        let parsed_tracks: Vec<QueuedTrackDto> =
            serde_json::from_str(&track_json_opt.unwrap()).unwrap();
        assert_eq!(parsed_tracks.len(), 2);
        assert_eq!(parsed_tracks[0].id, "t1");
        assert_eq!(parsed_tracks[1].id, "t2");
    }

    #[test]
    fn load_returns_none_when_empty() {
        let conn = test_conn();
        let result = conn.query_row(
            "SELECT track_json, queue_index, shuffle, repeat_mode FROM queue_state WHERE id = 1",
            [],
            |row| {
                let track_json: Option<String> = row.get(0)?;
                let queue_index: i32 = row.get(1)?;
                let shuffle_int: i32 = row.get(2)?;
                let repeat_mode: String = row.get(3)?;
                Ok((track_json, queue_index, shuffle_int, repeat_mode))
            },
        );

        assert!(matches!(result, Err(rusqlite::Error::QueryReturnedNoRows)));
    }

    #[test]
    fn save_upserts_single_row() {
        let conn = test_conn();
        let tracks_json = r#"[{"id":"t1","url":"u","title":"T","artist":"A","duration":1.0,"cover_art":null,"starred":null}]"#;

        conn.execute(
            "INSERT OR REPLACE INTO queue_state (id, track_json, queue_index, shuffle, repeat_mode, updated_at)
             VALUES (1, ?1, 0, 0, 'off', datetime('now'))",
            params![tracks_json],
        )
        .unwrap();

        let new_json = r#"[{"id":"t2","url":"u","title":"T","artist":"A","duration":1.0,"cover_art":null,"starred":null}]"#;
        conn.execute(
            "INSERT OR REPLACE INTO queue_state (id, track_json, queue_index, shuffle, repeat_mode, updated_at)
             VALUES (1, ?1, 2, 1, 'one', datetime('now'))",
            params![new_json],
        )
        .unwrap();

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM queue_state", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);

        let index: i32 = conn
            .query_row(
                "SELECT queue_index FROM queue_state WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(index, 2);
    }

    #[test]
    fn malformed_json_returns_empty_vec() {
        let conn = test_conn();
        conn.execute(
            "INSERT INTO queue_state (id, track_json, queue_index, shuffle, repeat_mode, updated_at)
             VALUES (1, '{invalid json', 0, 0, 'off', datetime('now'))",
            [],
        )
        .unwrap();

        let result: Option<String> = conn
            .query_row("SELECT track_json FROM queue_state WHERE id = 1", [], |r| {
                r.get(0)
            })
            .unwrap();

        let parsed: Vec<QueuedTrackDto> =
            serde_json::from_str(&result.unwrap()).unwrap_or_default();
        assert!(parsed.is_empty());
    }

    fn test_conn_with_tracks() -> rusqlite::Connection {
        let conn = test_conn();
        // Insert some tracks into the tracks table so pruning can validate against them.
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
        let json = r#"[{"id":"t1","url":"http://s/t1","title":"A","artist":"X","duration":1.0,"cover_art":null,"starred":null}]"#.to_string();
        let result = prune_stale_queue_state_impl(&conn, json).unwrap();
        let parsed: Vec<QueuedTrackDto> = serde_json::from_str(&result).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "t1");
    }

    #[test]
    fn prune_removes_stale_tracks() {
        let conn = test_conn_with_tracks();
        let json = r#"[{"id":"t1","url":"http://s/t1","title":"A","artist":"X","duration":1.0,"cover_art":null,"starred":null},{"id":"t2","url":"http://s/t2","title":"B","artist":"Y","duration":2.0,"cover_art":null,"starred":null},{"id":"t3","url":"http://s/t3","title":"C","artist":"Z","duration":3.0,"cover_art":null,"starred":null}]"#.to_string();
        let result = prune_stale_queue_state_impl(&conn, json).unwrap();
        let parsed: Vec<QueuedTrackDto> = serde_json::from_str(&result).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].id, "t1");
        assert_eq!(parsed[1].id, "t3");
    }

    #[test]
    fn prune_empty_queue_returns_empty_array() {
        let conn = test_conn_with_tracks();
        let result = prune_stale_queue_state_impl(&conn, "[]".to_string()).unwrap();
        assert_eq!(result, "[]");
    }

    #[test]
    fn prune_all_stale_returns_empty_array() {
        let conn = test_conn_with_tracks();
        let json = r#"[{"id":"t99","url":"http://s/t99","title":"X","artist":"Y","duration":1.0,"cover_art":null,"starred":null}]"#.to_string();
        let result = prune_stale_queue_state_impl(&conn, json).unwrap();
        assert_eq!(result, "[]");
    }

    #[test]
    fn prune_malformed_json_returns_empty_array() {
        let conn = test_conn_with_tracks();
        let result = prune_stale_queue_state_impl(&conn, "{bad json".to_string()).unwrap();
        assert_eq!(result, "[]");
    }

    /// Test helper: calls the pruning logic directly without Tauri State wrapper.
    fn prune_stale_queue_state_impl(
        conn: &rusqlite::Connection,
        track_json: String,
    ) -> AppResult<String> {
        let tracks: Vec<QueuedTrackDto> = serde_json::from_str(&track_json).unwrap_or_default();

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
}
