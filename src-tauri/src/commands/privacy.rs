use crate::cover_cache::CoverCache;
use crate::db::DbState;
use crate::download_manager::DownloadManager;
use crate::error::{AppError, AppResult};
use tauri::State;

/// Full local data wipe: clear library tables, queue, pending scrobbles,
/// downloaded music, and cover cache. Credentials are cleared client-side
/// (keychain + localStorage) by the caller. Idempotent.
#[tauri::command]
pub fn wipe_all_data(db: State<'_, DbState>, cover_cache: State<'_, CoverCache>) -> AppResult<()> {
    // Clear download files + track_downloads rows first (takes conn lock itself).
    DownloadManager::clear_all_cache(&db.conn)?;

    let conn = db
        .conn
        .lock()
        .map_err(|_| AppError::System("database lock poisoned".into()))?;

    // Children before parents where no CASCADE; CASCADE handles the rest.
    for table in [
        "queue_state",
        "scrobble_queue",
        "playlist_tracks",
        "playlists",
        "tracks",
        "albums",
        "artists",
        "sync_state",
    ] {
        conn.execute(&format!("DELETE FROM {table}"), [])
            .map_err(|e| AppError::Storage(format!("wipe {table}: {e}")))?;
    }
    // FTS delete triggers clean artists_fts/albums_fts/tracks_fts.

    drop(conn);
    cover_cache.clear()?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use crate::db::in_memory_db;

    #[test]
    fn wipe_clears_library_and_queue() {
        let conn = in_memory_db();
        conn.execute("INSERT INTO artists (id, name) VALUES ('a1', 'X')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO albums (id, name, artist, artist_id) VALUES ('al1', 'Y', 'X', 'a1')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tracks (id, title, duration, album_id, artist_id) VALUES ('t1', 'Z', 1, 'al1', 'a1')",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO playlists (id, name) VALUES ('p1', 'P')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO queue_state (id, track_json, queue_index, updated_at) VALUES (1, '{}', 0, 'now')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO scrobble_queue (track_id, time_ms, next_attempt_at) VALUES ('t1', 1, 1)",
            [],
        )
        .unwrap();

        for table in [
            "queue_state",
            "scrobble_queue",
            "playlist_tracks",
            "playlists",
            "tracks",
            "albums",
            "artists",
            "sync_state",
        ] {
            conn.execute(&format!("DELETE FROM {table}"), []).unwrap();
        }

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM tracks", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM artists", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM artists_fts", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM queue_state", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }
}
