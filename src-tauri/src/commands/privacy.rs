use crate::cover_cache::CoverCache;
use crate::db::DbState;
use crate::download_manager::DownloadManager;
use crate::error::{AppError, AppResult};
use tauri::State;

/// Tables wiped by Delete All Data, children before parents where no CASCADE
/// rides along (CASCADE handles the rest).
const WIPE_TABLES: &[&str] = &[
    "pinned_comforts",
    "eq_profiles",
    "audio_output_preferences",
    "lyrics_cache",
    "queue_state",
    "scrobble_queue",
    "offline_mutations",
    "playlist_snapshots",
    "playlist_tracks",
    "playlists",
    "tracks",
    "albums",
    "artists",
    "sync_state",
    "rate_limit_state",
];

/// Delete every library row. Pure so tests can drive it directly.
pub fn wipe_library_rows(conn: &rusqlite::Connection) -> AppResult<()> {
    for table in WIPE_TABLES {
        // rate_limit_state only exists when the rate limiter opened its own
        // connection first — tolerate its absence on main connections that
        // never ran RATE_LIMIT_DDL.
        let result = conn.execute(&format!("DELETE FROM {table}"), []);
        match result {
            Ok(_) => {}
            Err(e) if *table == "rate_limit_state" && e.to_string().contains("no such table") => {}
            Err(e) => return Err(AppError::Storage(format!("wipe {table}: {e}"))),
        }
    }
    // FTS delete triggers clean artists_fts/albums_fts/tracks_fts.
    Ok(())
}

/// Reclaim freelist pages after a wipe so deleted rows do not linger in the
/// SQLite file. VACUUM refuses to run inside a transaction (we never are
/// here) and can fail if another connection holds a read lock — callers treat
/// it as best-effort: the rows are already gone.
///
/// **Not a secure erase.** This plus `PRAGMA secure_delete` removes the rows
/// from the file's live pages, but flash wear-levelling and copy-on-write file
/// systems can leave the old blocks recoverable, so the app says exactly that
/// in the wipe confirmation and in `PRIVACY.md` — the latter guarded by
/// `privacy_docs_state_the_erase_limit`.
pub fn vacuum_after_wipe(conn: &rusqlite::Connection) -> AppResult<()> {
    conn.execute("VACUUM", [])?;
    Ok(())
}

/// Full local data wipe of DB rows + download files: global by design
/// (Delete All Data clears EVERY server's downloads, rows, and queue).
/// Extracted from the command so tests can exercise the VACUUM path against
/// a real file-backed database.
pub fn wipe_all_data_inner(
    conn: &std::sync::Mutex<rusqlite::Connection>,
    db_path: &std::path::Path,
) -> AppResult<()> {
    // Clear download files + track_downloads rows first (takes conn lock itself).
    DownloadManager::clear_all_cache(conn)?;

    {
        let conn = conn
            .lock()
            .map_err(|_| AppError::System("database lock poisoned".into()))?;
        wipe_library_rows(&conn)?;
    }

    // VACUUM outside any transaction (its own lock scope, best-effort).
    let vacuum = {
        let conn = conn
            .lock()
            .map_err(|_| AppError::System("database lock poisoned".into()))?;
        vacuum_after_wipe(&conn)
    };
    if let Err(e) = vacuum {
        tracing::warn!(target: "privacy", "post-wipe VACUUM failed: {e}");
    }
    // VACUUM rewrites the DB file (and resets WAL/SHM sidecars) — restore
    // owner-only 0600 permissions on all three.
    crate::db::restrict_file_permissions(db_path);
    Ok(())
}

/// Full local data wipe: clear library tables, queue, pending scrobbles,
/// downloaded music, and cover cache. Credentials are cleared client-side
/// (keychain + localStorage) by the caller. Idempotent.
///
/// Async (ticket 13): the wipe deletes files and VACUUMs the DB — running it
/// on the main thread froze the UI. The writer lock is held only in the same
/// short phases `wipe_all_data_inner` already uses; no guard crosses an await.
#[tauri::command]
pub async fn wipe_all_data(
    db: State<'_, DbState>,
    cover_cache: State<'_, CoverCache>,
) -> AppResult<()> {
    wipe_all_data_inner(&db.conn, db.path())?;
    cover_cache.clear()?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db::in_memory_db;
    use std::sync::Mutex;

    fn seed_library(conn: &rusqlite::Connection) {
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
            "INSERT INTO playlist_snapshots (server_id, playlist_id, position, track_id)
             VALUES ('', 'p1', 0, 't1')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO queue_state (server_id, track_json, queue_index, updated_at) VALUES ('', '{}', 0, 'now')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO scrobble_queue (track_id, time_ms, next_attempt_at) VALUES ('t1', 1, 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO offline_mutations (server_id, entity_type, entity_id, op_type, payload, created_at)
             VALUES ('s1', 'star_song', 't1', 'star', '{}', 1)",
            [],
        )
        .unwrap();
    }

    fn assert_library_empty(conn: &rusqlite::Connection) {
        for table in WIPE_TABLES {
            if *table == "rate_limit_state" {
                continue; // optional table, covered by its own existence
            }
            let count: i64 = conn
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                .unwrap();
            assert_eq!(count, 0, "table {table} must be empty after wipe");
        }
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM artists_fts", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0, "FTS shadow tables must be empty after wipe");
    }

    #[test]
    fn wipe_clears_library_and_queue() {
        let conn = in_memory_db();
        seed_library(&conn);
        wipe_library_rows(&conn).unwrap();
        assert_library_empty(&conn);
    }

    /// Ticket 17: play history rides the `tracks` rows, so the privacy wipe
    /// removes it with no separate table to remember — Delete All Data must
    /// never leave listening history behind.
    #[test]
    fn wipe_clears_play_history() {
        let conn = in_memory_db();
        seed_library(&conn);
        conn.execute(
            "UPDATE tracks SET play_count = 42, last_played_at = '2024-06-01 10:00:00'",
            [],
        )
        .unwrap();
        let plays: i64 = conn
            .query_row("SELECT play_count FROM tracks WHERE id = 't1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(plays, 42, "precondition: history must exist");

        wipe_library_rows(&conn).unwrap();

        let (rows, stamped): (i64, i64) = conn
            .query_row(
                "SELECT COUNT(*), COUNT(last_played_at) FROM tracks",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(rows, 0, "play history rows must be wiped with tracks");
        assert_eq!(stamped, 0);
    }

    /// Ticket 07 docs assertion: neither privacy nor security docs may imply
    /// the local database is encrypted at rest (plaintext-at-rest is the
    /// documented, deliberate decision — owner-only 0600, no SQLCipher).
    /// Phrases are chosen to avoid false positives on legitimate wording such
    /// as "shown at rest" (UI indicator) or "not encrypted (HTTP)".
    #[test]
    fn docs_do_not_imply_at_rest_encryption() {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        for doc in ["../PRIVACY.md", "../SECURITY.md"] {
            let path = manifest.join(doc);
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("read {doc}: {e}"))
                .to_lowercase();
            for claim in [
                "sqlcipher",
                "database is encrypted",
                "encrypted database",
                "encrypted at rest",
                "encrypted on disk",
            ] {
                assert!(
                    !text.contains(claim),
                    "{doc} must not imply at-rest encryption: found {claim:?}"
                );
            }
        }
    }

    /// The wipe's own limit must be stated where the claim lives. VACUUM +
    /// `secure_delete` raise the bar; flash wear-levelling and copy-on-write
    /// file systems mean they are not a guarantee, and copies outside the
    /// app's directories are out of reach entirely. A wipe that implies
    /// otherwise is the finding this guards against.
    #[test]
    fn privacy_docs_state_the_erase_limit() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../PRIVACY.md");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read PRIVACY.md: {e}"))
            .to_lowercase();
        for phrase in ["secure erase", "wear-levelling", "recoverable"] {
            assert!(
                text.contains(phrase),
                "PRIVACY.md must state the erase limit: missing {phrase:?}"
            );
        }
    }

    /// Ticket 07: wipe → VACUUM → integrity on a real file-backed DB.
    /// Exercises the exact path `wipe_all_data` runs, including the
    /// permission restore after VACUUM rewrites the file.
    #[test]
    fn wipe_then_vacuum_keeps_db_intact_and_owner_only() {
        let dir = std::env::temp_dir().join(format!("resonance_wipe_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("resonance.sqlite");

        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA secure_delete = ON;
             PRAGMA journal_mode = WAL;",
        )
        .unwrap();
        conn.execute_batch(crate::db::SCHEMA).unwrap();
        conn.execute_batch(crate::db::FTS_SCHEMA).unwrap();
        // Two servers of data — the wipe is global by design.
        conn.execute(
            "INSERT INTO artists (server_id, id, name) VALUES ('srv-a', 'a1', 'A')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO artists (server_id, id, name) VALUES ('srv-b', 'b1', 'B')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO queue_state (server_id, track_json, queue_index, updated_at)
             VALUES ('srv-a', '[]', 0, 'now')",
            [],
        )
        .unwrap();
        drop(conn);

        let shared = Mutex::new(rusqlite::Connection::open(&db_path).unwrap());
        {
            let c = shared.lock().unwrap();
            c.execute_batch("PRAGMA secure_delete = ON; PRAGMA journal_mode = WAL;")
                .unwrap();
        }
        wipe_all_data_inner(&shared, &db_path).unwrap();

        // Rows gone, database still healthy.
        {
            let c = shared.lock().unwrap();
            assert_library_empty(&c);
            let integrity: String = c
                .query_row("PRAGMA integrity_check", [], |r| r.get(0))
                .unwrap();
            assert_eq!(
                integrity, "ok",
                "DB must pass integrity_check after wipe+VACUUM"
            );
            // secure_delete is per-connection; the wipe connection must have it ON.
            let secure: i64 = c
                .query_row("PRAGMA secure_delete", [], |r| r.get(0))
                .unwrap();
            assert_eq!(secure, 1, "wipe connection must have secure_delete ON");
        }

        // DB + WAL/SHM remain owner-only after VACUUM rewrote the file (unix).
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for suffix in ["", "-wal", "-shm"] {
                let mut p = db_path.clone().into_os_string();
                p.push(suffix);
                let path = std::path::Path::new(&p);
                if !path.exists() {
                    continue;
                }
                let mode = std::fs::metadata(path).unwrap().permissions().mode();
                assert_eq!(
                    mode & 0o777,
                    0o600,
                    "{path:?} must be 0600 after wipe+VACUUM, got {:o}",
                    mode & 0o777
                );
            }
        }

        drop(shared);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
