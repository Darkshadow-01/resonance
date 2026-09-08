use crate::error::AppResult;
use rusqlite::Connection;
use std::sync::Mutex;
use tauri::Manager;

pub struct DbState {
    pub conn: Mutex<Connection>,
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

    CREATE TABLE IF NOT EXISTS download_queue (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        track_id TEXT NOT NULL,
        priority INTEGER NOT NULL DEFAULT 0,
        requested_at TEXT NOT NULL,
        status TEXT NOT NULL DEFAULT 'queued',
        error_message TEXT,
        retry_count INTEGER NOT NULL DEFAULT 0,
        FOREIGN KEY(track_id) REFERENCES tracks(id) ON DELETE CASCADE
    );

    CREATE TABLE IF NOT EXISTS sync_state (
        key TEXT PRIMARY KEY,
        value TEXT
    );

    CREATE INDEX IF NOT EXISTS idx_track_downloads_status ON track_downloads(status);
    CREATE INDEX IF NOT EXISTS idx_track_downloads_last_played ON track_downloads(last_played_at);
    CREATE INDEX IF NOT EXISTS idx_download_queue_status ON download_queue(status);
    CREATE INDEX IF NOT EXISTS idx_download_queue_priority ON download_queue(priority DESC);
";

pub const FTS_SCHEMA: &str = "
    CREATE VIRTUAL TABLE IF NOT EXISTS artists_fts USING fts5(
        id UNINDEXED, name, content=\"artists\", content_rowid=\"rowid\"
    );
    CREATE VIRTUAL TABLE IF NOT EXISTS albums_fts USING fts5(
        id UNINDEXED, name, artist, genre, content=\"albums\", content_rowid=\"rowid\"
    );
    CREATE VIRTUAL TABLE IF NOT EXISTS tracks_fts USING fts5(
        id UNINDEXED, title, artist, album, genre, content=\"tracks\", content_rowid=\"rowid\"
    );
    CREATE TRIGGER IF NOT EXISTS artists_fts_insert AFTER INSERT ON artists BEGIN
        INSERT INTO artists_fts(id, name) VALUES (new.id, new.name);
    END;
    CREATE TRIGGER IF NOT EXISTS artists_fts_update AFTER UPDATE ON artists BEGIN
        UPDATE artists_fts SET name = new.name WHERE id = old.id;
    END;
    CREATE TRIGGER IF NOT EXISTS artists_fts_delete AFTER DELETE ON artists BEGIN
        DELETE FROM artists_fts WHERE id = old.id;
    END;
    CREATE TRIGGER IF NOT EXISTS albums_fts_insert AFTER INSERT ON albums BEGIN
        INSERT INTO albums_fts(id, name, artist, genre) VALUES (new.id, new.name, new.artist, new.genre);
    END;
    CREATE TRIGGER IF NOT EXISTS albums_fts_update AFTER UPDATE ON albums BEGIN
        UPDATE albums_fts SET name = new.name, artist = new.artist, genre = new.genre WHERE id = old.id;
    END;
    CREATE TRIGGER IF NOT EXISTS albums_fts_delete AFTER DELETE ON albums BEGIN
        DELETE FROM albums_fts WHERE id = old.id;
    END;
    CREATE TRIGGER IF NOT EXISTS tracks_fts_insert AFTER INSERT ON tracks BEGIN
        INSERT INTO tracks_fts(id, title, artist, album, genre) VALUES (new.id, new.title, new.artist, new.album, new.genre);
    END;
    CREATE TRIGGER IF NOT EXISTS tracks_fts_update AFTER UPDATE ON tracks BEGIN
        UPDATE tracks_fts SET title = new.title, artist = new.artist, album = new.album, genre = new.genre WHERE id = old.id;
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
    conn
}

pub fn init_db(app_handle: &tauri::AppHandle) -> AppResult<Connection> {
    let app_dir = app_handle
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| std::path::PathBuf::from("."));
    std::fs::create_dir_all(&app_dir).unwrap_or_default();

    let db_path = app_dir.join("resonance.sqlite");
    let conn = Connection::open(db_path)?;

    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA journal_mode = WAL;",
    )?;

    conn.execute_batch(SCHEMA)?;
    conn.execute_batch(FTS_SCHEMA)?;

    Ok(conn)
}
