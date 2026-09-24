use crate::error::AppResult;
use rusqlite::{Connection, OpenFlags};
use std::sync::Mutex;
use tauri::Manager;

pub struct DbState {
    /// Write connection (mutex-guarded).
    pub conn: Mutex<Connection>,
    /// Second read-only connection for list/search queries (WAL allows concurrent readers).
    pub reader: Mutex<Connection>,
}

/// All DDL statements as a single constant.
pub const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS artists (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        album_count INTEGER,
        cover_art TEXT,
        artist_image_url TEXT,
        starred TEXT
    );

    CREATE TABLE IF NOT EXISTS albums (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        artist TEXT NOT NULL,
        artist_id TEXT NOT NULL,
        song_count INTEGER,
        duration INTEGER,
        created TEXT,
        cover_art TEXT,
        year INTEGER,
        genre TEXT,
        starred TEXT,
        FOREIGN KEY(artist_id) REFERENCES artists(id) ON DELETE CASCADE
    );

    CREATE TABLE IF NOT EXISTS tracks (
        id TEXT PRIMARY KEY,
        title TEXT NOT NULL,
        album TEXT,
        artist TEXT,
        track INTEGER,
        year INTEGER,
        genre TEXT,
        cover_art TEXT,
        size INTEGER,
        duration INTEGER NOT NULL,
        bit_rate INTEGER,
        path TEXT,
        album_id TEXT,
        artist_id TEXT,
        starred TEXT,
        track_gain REAL,
        album_gain REAL,
        track_peak REAL,
        album_peak REAL,
        FOREIGN KEY(album_id) REFERENCES albums(id) ON DELETE CASCADE,
        FOREIGN KEY(artist_id) REFERENCES artists(id) ON DELETE CASCADE
    );

    CREATE TABLE IF NOT EXISTS playlists (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        comment TEXT,
        owner TEXT,
        song_count INTEGER,
        duration INTEGER,
        created TEXT,
        cover_art TEXT
    );

    CREATE TABLE IF NOT EXISTS playlist_tracks (
        playlist_id TEXT NOT NULL,
        track_id TEXT NOT NULL,
        position INTEGER NOT NULL
    );

    CREATE TABLE IF NOT EXISTS track_downloads (
        track_id TEXT PRIMARY KEY,
        file_path TEXT NOT NULL,
        file_size INTEGER NOT NULL DEFAULT 0,
        downloaded_at TEXT NOT NULL,
        last_played_at TEXT,
        status TEXT NOT NULL DEFAULT 'completed',
        FOREIGN KEY(track_id) REFERENCES tracks(id) ON DELETE CASCADE
    );

    CREATE TABLE IF NOT EXISTS sync_state (
        key TEXT PRIMARY KEY,
        value TEXT
    );

    CREATE TABLE IF NOT EXISTS queue_state (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        track_json TEXT,
        queue_index INTEGER NOT NULL DEFAULT -1,
        shuffle INTEGER NOT NULL DEFAULT 0,
        repeat_mode TEXT NOT NULL DEFAULT 'off',
        updated_at TEXT NOT NULL
    );

    CREATE TABLE IF NOT EXISTS scrobble_queue (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        track_id TEXT NOT NULL,
        time_ms INTEGER NOT NULL,
        attempts INTEGER NOT NULL DEFAULT 0,
        next_attempt_at INTEGER NOT NULL
    );

    CREATE INDEX IF NOT EXISTS idx_track_downloads_status ON track_downloads(status);
    CREATE INDEX IF NOT EXISTS idx_track_downloads_last_played ON track_downloads(last_played_at);
    CREATE INDEX IF NOT EXISTS idx_scrobble_queue_next ON scrobble_queue(next_attempt_at);
    CREATE INDEX IF NOT EXISTS idx_albums_genre ON albums(genre);
    CREATE INDEX IF NOT EXISTS idx_albums_year ON albums(year);
    CREATE INDEX IF NOT EXISTS idx_tracks_genre ON tracks(genre);
    CREATE INDEX IF NOT EXISTS idx_tracks_year ON tracks(year);
";

pub const FTS_SCHEMA: &str = "
    CREATE VIRTUAL TABLE IF NOT EXISTS artists_fts USING fts5(
        id UNINDEXED, name
    );
    CREATE VIRTUAL TABLE IF NOT EXISTS albums_fts USING fts5(
        id UNINDEXED, name, artist, genre
    );
    CREATE VIRTUAL TABLE IF NOT EXISTS tracks_fts USING fts5(
        id UNINDEXED, title, artist, album, genre
    );
    CREATE TRIGGER IF NOT EXISTS artists_fts_insert AFTER INSERT ON artists BEGIN
        INSERT INTO artists_fts(id, name) VALUES (new.id, new.name);
    END;
    CREATE TRIGGER IF NOT EXISTS artists_fts_update AFTER UPDATE ON artists BEGIN
        DELETE FROM artists_fts WHERE id = old.id;
        INSERT INTO artists_fts(id, name) VALUES (new.id, new.name);
    END;
    CREATE TRIGGER IF NOT EXISTS artists_fts_delete AFTER DELETE ON artists BEGIN
        DELETE FROM artists_fts WHERE id = old.id;
    END;
    CREATE TRIGGER IF NOT EXISTS albums_fts_insert AFTER INSERT ON albums BEGIN
        INSERT INTO albums_fts(id, name, artist, genre) VALUES (new.id, new.name, new.artist, new.genre);
    END;
    CREATE TRIGGER IF NOT EXISTS albums_fts_update AFTER UPDATE ON albums BEGIN
        DELETE FROM albums_fts WHERE id = old.id;
        INSERT INTO albums_fts(id, name, artist, genre) VALUES (new.id, new.name, new.artist, new.genre);
    END;
    CREATE TRIGGER IF NOT EXISTS albums_fts_delete AFTER DELETE ON albums BEGIN
        DELETE FROM albums_fts WHERE id = old.id;
    END;
    CREATE TRIGGER IF NOT EXISTS tracks_fts_insert AFTER INSERT ON tracks BEGIN
        INSERT INTO tracks_fts(id, title, artist, album, genre) VALUES (new.id, new.title, new.artist, new.album, new.genre);
    END;
    CREATE TRIGGER IF NOT EXISTS tracks_fts_update AFTER UPDATE ON tracks BEGIN
        DELETE FROM tracks_fts WHERE id = old.id;
        INSERT INTO tracks_fts(id, title, artist, album, genre) VALUES (new.id, new.title, new.artist, new.album, new.genre);
    END;
    CREATE TRIGGER IF NOT EXISTS tracks_fts_delete AFTER DELETE ON tracks BEGIN
        DELETE FROM tracks_fts WHERE id = old.id;
    END;
";

#[allow(clippy::unwrap_used)]
pub fn in_memory_db() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute_batch(FTS_SCHEMA).unwrap();
    conn
}

pub fn init_db(app_handle: &tauri::AppHandle) -> AppResult<DbState> {
    let app_dir = app_handle
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| std::path::PathBuf::from("."));
    std::fs::create_dir_all(&app_dir).unwrap_or_default();

    let db_path = app_dir.join("resonance.sqlite");
    let conn = Connection::open(&db_path)?;

    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA journal_mode = WAL;",
    )?;

    conn.execute_batch(SCHEMA)?;
    conn.execute_batch(FTS_SCHEMA)?;

    // Migration: add ReplayGain columns if missing (CREATE IF NOT EXISTS won't alter existing tables).
    for col in ["track_gain", "album_gain", "track_peak", "album_peak"] {
        let has = {
            let mut stmt = conn.prepare("PRAGMA table_info(tracks)")?;
            let mut names = Vec::new();
            {
                let rows = stmt.query_map([], |row| row.get::<_, String>(1))?;
                for r in rows.flatten() {
                    names.push(r);
                }
            }
            names.iter().any(|n| n == col)
        };
        if !has {
            conn.execute(&format!("ALTER TABLE tracks ADD COLUMN {col} REAL"), [])?;
        }
    }

    // P0: strip legacy credential-bearing queue URLs on open (one-shot, idempotent).
    if let Err(e) = crate::commands::queue::migrate_strip_queue_urls(&conn) {
        tracing::warn!(target: "db", "queue URL migration failed: {}", e);
    }

    // Second read-only connection for list/search (WAL: concurrent readers OK).
    let reader = Connection::open_with_flags(
        &db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )?;

    // Owner-only file permissions on DB + WAL sidecars (unix).
    restrict_file_permissions(&db_path);

    Ok(DbState {
        conn: Mutex::new(conn),
        reader: Mutex::new(reader),
    })
}

/// Best-effort 0600 on a file path; no-op on non-unix or permission failures.
pub fn restrict_file_permissions(path: &std::path::Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        // WAL/SHM sidecars if present.
        for suffix in ["-wal", "-shm"] {
            let mut p = path.as_os_str().to_owned();
            p.push(suffix);
            let _ = std::fs::set_permissions(
                std::path::Path::new(&p),
                std::fs::Permissions::from_mode(0o600),
            );
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

#[cfg(test)]
#[cfg(unix)]
#[allow(clippy::unwrap_used)]
mod perm_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn restrict_file_permissions_sets_owner_only() {
        let dir = std::env::temp_dir().join(format!("resonance_perm_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("test.sqlite");
        std::fs::write(&db, b"x").unwrap();
        restrict_file_permissions(&db);
        let mode = std::fs::metadata(&db).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn fts_count(conn: &Connection, table: &str, id: &str) -> i64 {
        conn.query_row(
            &format!("SELECT COUNT(*) FROM {} WHERE id = ?1", table),
            [id],
            |row| row.get(0),
        )
        .unwrap()
    }

    #[test]
    fn insert_artist_populates_fts() {
        let conn = in_memory_db();
        conn.execute(
            "INSERT INTO artists (id, name) VALUES ('a1', 'Radiohead')",
            [],
        )
        .unwrap();
        assert_eq!(fts_count(&conn, "artists_fts", "a1"), 1);
    }

    #[test]
    fn update_artist_name_updates_fts() {
        let conn = in_memory_db();
        conn.execute(
            "INSERT INTO artists (id, name) VALUES ('a1', 'Radiohead')",
            [],
        )
        .unwrap();
        conn.execute("UPDATE artists SET name = 'Thom Yorke' WHERE id = 'a1'", [])
            .unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM artists_fts WHERE artists_fts MATCH 'Thom'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn delete_artist_removes_fts() {
        let conn = in_memory_db();
        conn.execute(
            "INSERT INTO artists (id, name) VALUES ('a1', 'Radiohead')",
            [],
        )
        .unwrap();
        conn.execute("DELETE FROM artists WHERE id = 'a1'", [])
            .unwrap();
        assert_eq!(fts_count(&conn, "artists_fts", "a1"), 0);
    }

    #[test]
    fn insert_album_populates_fts() {
        let conn = in_memory_db();
        conn.execute(
            "INSERT INTO artists (id, name) VALUES ('a1', 'Radiohead')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO albums (id, name, artist, artist_id) VALUES ('al1', 'OK Computer', 'Radiohead', 'a1')",
            [],
        )
        .unwrap();
        assert_eq!(fts_count(&conn, "albums_fts", "al1"), 1);
    }

    #[test]
    fn update_album_name_updates_fts() {
        let conn = in_memory_db();
        conn.execute(
            "INSERT INTO artists (id, name) VALUES ('a1', 'Radiohead')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO albums (id, name, artist, artist_id) VALUES ('al1', 'OK Computer', 'Radiohead', 'a1')",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE albums SET name = 'OK Computer (Remastered)' WHERE id = 'al1'",
            [],
        )
        .unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM albums_fts WHERE albums_fts MATCH 'Remastered'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn delete_album_removes_fts() {
        let conn = in_memory_db();
        conn.execute(
            "INSERT INTO artists (id, name) VALUES ('a1', 'Radiohead')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO albums (id, name, artist, artist_id) VALUES ('al1', 'OK Computer', 'Radiohead', 'a1')",
            [],
        )
        .unwrap();
        conn.execute("DELETE FROM albums WHERE id = 'al1'", [])
            .unwrap();
        assert_eq!(fts_count(&conn, "albums_fts", "al1"), 0);
    }

    #[test]
    fn insert_track_populates_fts() {
        let conn = in_memory_db();
        conn.execute(
            "INSERT INTO artists (id, name) VALUES ('a1', 'Radiohead')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO albums (id, name, artist, artist_id) VALUES ('al1', 'OK Computer', 'Radiohead', 'a1')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tracks (id, title, album, artist, duration, album_id, artist_id) VALUES ('t1', 'Paranoid Android', 'OK Computer', 'Radiohead', 382, 'al1', 'a1')",
            [],
        )
        .unwrap();
        assert_eq!(fts_count(&conn, "tracks_fts", "t1"), 1);
    }

    #[test]
    fn update_track_title_updates_fts() {
        let conn = in_memory_db();
        conn.execute(
            "INSERT INTO artists (id, name) VALUES ('a1', 'Radiohead')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO albums (id, name, artist, artist_id) VALUES ('al1', 'OK Computer', 'Radiohead', 'a1')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tracks (id, title, album, artist, duration, album_id, artist_id) VALUES ('t1', 'Paranoid Android', 'OK Computer', 'Radiohead', 382, 'al1', 'a1')",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE tracks SET title = 'Paranoid Android (Live)' WHERE id = 't1'",
            [],
        )
        .unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tracks_fts WHERE tracks_fts MATCH 'Live'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn delete_track_removes_fts() {
        let conn = in_memory_db();
        conn.execute(
            "INSERT INTO artists (id, name) VALUES ('a1', 'Radiohead')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO albums (id, name, artist, artist_id) VALUES ('al1', 'OK Computer', 'Radiohead', 'a1')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tracks (id, title, album, artist, duration, album_id, artist_id) VALUES ('t1', 'Paranoid Android', 'OK Computer', 'Radiohead', 382, 'al1', 'a1')",
            [],
        )
        .unwrap();
        conn.execute("DELETE FROM tracks WHERE id = 't1'", [])
            .unwrap();
        assert_eq!(fts_count(&conn, "tracks_fts", "t1"), 0);
    }
}
