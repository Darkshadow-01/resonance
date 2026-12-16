use crate::error::AppResult;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};

pub struct DbState {
    /// Write connection (mutex-guarded).
    pub conn: Mutex<Connection>,
    /// Second read-only connection for list/search queries (WAL allows concurrent readers).
    pub reader: Mutex<Connection>,
    /// File backing both connections. Exposed so other persistent state
    /// (e.g. `RateLimitState`) can open the same database file.
    path: PathBuf,
    /// Active server id (`AuthConfig::server_id()`). All row-scoped reads/writes
    /// filter on this value. Empty string = no active server (queries match nothing).
    active: RwLock<String>,
}

impl DbState {
    /// Path of the SQLite file backing this state.
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn active_server_id(&self) -> AppResult<String> {
        self.active
            .read()
            .map(|s| s.clone())
            .map_err(|e| crate::error::AppError::System(e.to_string()))
    }

    pub fn set_active_server_id(&self, sid: impl Into<String>) -> AppResult<()> {
        *self
            .active
            .write()
            .map_err(|e| crate::error::AppError::System(e.to_string()))? = sid.into();
        Ok(())
    }
}

/// All DDL statements as a single constant.
pub const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS artists (
        server_id TEXT NOT NULL DEFAULT '',
        id TEXT NOT NULL,
        name TEXT NOT NULL,
        album_count INTEGER,
        cover_art TEXT,
        artist_image_url TEXT,
        starred TEXT,
        PRIMARY KEY (server_id, id)
    );

    CREATE TABLE IF NOT EXISTS albums (
        server_id TEXT NOT NULL DEFAULT '',
        id TEXT NOT NULL,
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
        rating INTEGER,
        PRIMARY KEY (server_id, id),
        FOREIGN KEY(server_id, artist_id) REFERENCES artists(server_id, id) ON DELETE CASCADE
    );

    CREATE TABLE IF NOT EXISTS tracks (
        server_id TEXT NOT NULL DEFAULT '',
        id TEXT NOT NULL,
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
        -- Ticket 17: local play stats (privacy-sensitive — wiped with the
        -- tracks rows by wipe_all_data; ride server_id, no separate table).
        play_count INTEGER NOT NULL DEFAULT 0,
        last_played_at TEXT,
        -- Ticket 35: 1..5 server rating, NULL = unrated (rating 0 clears).
        rating INTEGER,
        -- OpenSubsonic audio fidelity fields (optional on non-OpenSubsonic servers).
        bit_depth INTEGER,
        sampling_rate INTEGER,
        channel_count INTEGER,
        suffix TEXT,
        PRIMARY KEY (server_id, id),
        FOREIGN KEY(server_id, album_id) REFERENCES albums(server_id, id) ON DELETE CASCADE,
        FOREIGN KEY(server_id, artist_id) REFERENCES artists(server_id, id) ON DELETE CASCADE
    );

    CREATE TABLE IF NOT EXISTS playlists (
        server_id TEXT NOT NULL DEFAULT '',
        id TEXT NOT NULL,
        name TEXT NOT NULL,
        comment TEXT,
        owner TEXT,
        song_count INTEGER,
        duration INTEGER,
        created TEXT,
        cover_art TEXT,
        -- Ticket 36: server-side smart-playlist signal (readonly+validUntil);
        -- never evaluated locally — Resonance only mirrors what the server says.
        smart INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (server_id, id)
    );

    -- One row per (server, playlist, position): a playlist is an ordered
    -- list, so two entries may share a track but never a slot. SQLite cannot
    -- make this DEFERRABLE (DEFERRABLE is foreign-key-only for table-level
    -- constraints), so instead every writer maintains the invariant that
    -- rowid order ascends with position order within a playlist — append at
    -- MAX+1, delete+reinsert 0..n, payload-order sync, ROW_NUMBER rebuild —
    -- which makes `compact_positions`' single-UPDATE renumbering provably
    -- collision-free (it visits rows in ascending position order and each
    -- target rank is free). Legacy tables without this constraint are
    -- rebuilt by `migrate_playlist_tracks_uniqueness`.
    CREATE TABLE IF NOT EXISTS playlist_tracks (
        server_id TEXT NOT NULL DEFAULT '',
        playlist_id TEXT NOT NULL,
        track_id TEXT NOT NULL,
        position INTEGER NOT NULL,
        UNIQUE (server_id, playlist_id, position)
    );

    -- Ticket 09: last server-observed track order per playlist. This is the
    -- baseline queued mutations carry as `baseTrackIds`; it is NEVER sourced
    -- from `playlist_tracks`, which is optimistically mutated at enqueue.
    -- No FK, mirroring `playlist_tracks` (the set-diff and delete paths
    -- order their deletes explicitly). An empty playlist has no rows and
    -- reads as absent.
    CREATE TABLE IF NOT EXISTS playlist_snapshots (
        server_id TEXT NOT NULL DEFAULT '',
        playlist_id TEXT NOT NULL,
        position INTEGER NOT NULL,
        track_id TEXT NOT NULL,
        PRIMARY KEY (server_id, playlist_id, position)
    );

    CREATE TABLE IF NOT EXISTS track_downloads (
        server_id TEXT NOT NULL DEFAULT '',
        track_id TEXT NOT NULL,
        file_path TEXT NOT NULL,
        file_size INTEGER NOT NULL DEFAULT 0,
        downloaded_at TEXT NOT NULL,
        last_played_at TEXT,
        status TEXT NOT NULL DEFAULT 'completed',
        PRIMARY KEY (server_id, track_id),
        FOREIGN KEY(server_id, track_id) REFERENCES tracks(server_id, id) ON DELETE CASCADE
    );

    CREATE TABLE IF NOT EXISTS sync_state (
        server_id TEXT NOT NULL DEFAULT '',
        key TEXT NOT NULL,
        value TEXT,
        PRIMARY KEY (server_id, key)
    );

    -- One row per server: PRIMARY KEY (server_id) is the isolation boundary.
    -- (Pre-0.x builds had `id INTEGER PRIMARY KEY CHECK (id = 1)` — a single
    -- global row, so saving server B's queue overwrote server A's;
    -- `migrate_queue_state_scoping` rebuilds that shape in place.)
    CREATE TABLE IF NOT EXISTS queue_state (
        server_id TEXT NOT NULL PRIMARY KEY,
        track_json TEXT,
        queue_index INTEGER NOT NULL DEFAULT -1,
        shuffle INTEGER NOT NULL DEFAULT 0,
        repeat_mode TEXT NOT NULL DEFAULT 'off',
        updated_at TEXT NOT NULL
    );

    CREATE TABLE IF NOT EXISTS scrobble_queue (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        server_id TEXT NOT NULL DEFAULT '',
        track_id TEXT NOT NULL,
        time_ms INTEGER NOT NULL,
        attempts INTEGER NOT NULL DEFAULT 0,
        next_attempt_at INTEGER NOT NULL
    );

    -- Durable offline outbox: star/playlist mutations queued while offline.
    -- Local library change is applied in the same transaction as the row
    -- insert (enqueue); flush replays the server call and deletes the row.
    -- Rows are scoped to one server_id and cleared on switch/logout/wipe.
    CREATE TABLE IF NOT EXISTS offline_mutations (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        server_id TEXT NOT NULL,
        entity_type TEXT NOT NULL,
        entity_id TEXT NOT NULL,
        op_type TEXT NOT NULL,
        payload TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        attempt_count INTEGER NOT NULL DEFAULT 0,
        last_attempt_at INTEGER,
        last_error TEXT
    );

    CREATE INDEX IF NOT EXISTS idx_track_downloads_status ON track_downloads(status);
    CREATE INDEX IF NOT EXISTS idx_track_downloads_last_played ON track_downloads(last_played_at);
    CREATE INDEX IF NOT EXISTS idx_scrobble_queue_next ON scrobble_queue(next_attempt_at);
    CREATE INDEX IF NOT EXISTS idx_scrobble_queue_server ON scrobble_queue(server_id, next_attempt_at);
    CREATE INDEX IF NOT EXISTS idx_albums_genre ON albums(genre);
    CREATE INDEX IF NOT EXISTS idx_albums_year ON albums(year);
    CREATE INDEX IF NOT EXISTS idx_tracks_genre ON tracks(genre);
    CREATE INDEX IF NOT EXISTS idx_tracks_year ON tracks(year);
    CREATE INDEX IF NOT EXISTS idx_playlist_tracks_playlist ON playlist_tracks(playlist_id, position);
    CREATE INDEX IF NOT EXISTS idx_offline_mutations_server ON offline_mutations(server_id, created_at);
    CREATE INDEX IF NOT EXISTS idx_offline_mutations_entity ON offline_mutations(entity_type, entity_id);
    -- Composite indexes for the hot server-scoped query shapes:
    -- recently-added / ORDER BY created, per-artist album lists, album track lists.
    -- The trailing sort columns (created / year / track) let SQLite answer the
    -- query's ORDER BY straight off the index (no temp b-tree).
    CREATE INDEX IF NOT EXISTS idx_albums_server_created ON albums(server_id, created);
    CREATE INDEX IF NOT EXISTS idx_albums_server_artist ON albums(server_id, artist_id, year);
    CREATE INDEX IF NOT EXISTS idx_tracks_server_album ON tracks(server_id, album_id, track);
    -- Ticket 12 composite indexes. Each one matches a hot server-scoped
    -- query shape exactly, so the plan seeks instead of scanning the
    -- server partition (and, for the ORDER BY columns, skips the temp
    -- b-tree):
    --   favorites: starred IS NOT NULL ORDER BY starred DESC (3 queries)
    --   name-sorted browse: ORDER BY name COLLATE NOCASE (artists/playlists)
    --   genre/year pages: WHERE genre|year = ? ORDER BY created DESC, rowid DESC
    CREATE INDEX IF NOT EXISTS idx_tracks_server_starred ON tracks(server_id, starred);
    CREATE INDEX IF NOT EXISTS idx_albums_server_starred ON albums(server_id, starred);
    CREATE INDEX IF NOT EXISTS idx_artists_server_starred ON artists(server_id, starred);
    CREATE INDEX IF NOT EXISTS idx_artists_server_name_nocase ON artists(server_id, name COLLATE NOCASE);
    CREATE INDEX IF NOT EXISTS idx_playlists_server_name_nocase ON playlists(server_id, name COLLATE NOCASE);
    CREATE INDEX IF NOT EXISTS idx_albums_server_genre_created ON albums(server_id, genre, created);
    CREATE INDEX IF NOT EXISTS idx_albums_server_year_created ON albums(server_id, year, created);
    -- Ticket 17: recently-played ordering (server_id partition, recency sort).
    CREATE INDEX IF NOT EXISTS idx_tracks_server_last_played ON tracks(server_id, last_played_at);

    -- Sanctuary pinned comforts: up to 5 albums, playlists, or artists per server.
    CREATE TABLE IF NOT EXISTS pinned_comforts (
        server_id TEXT NOT NULL DEFAULT '',
        kind TEXT NOT NULL,
        entity_id TEXT NOT NULL,
        title TEXT NOT NULL,
        subtitle TEXT,
        cover_art TEXT,
        sort_order INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL DEFAULT (datetime('now')),
        PRIMARY KEY (server_id, kind, entity_id)
    );
    CREATE INDEX IF NOT EXISTS idx_pinned_comforts_order ON pinned_comforts(server_id, sort_order, created_at);

    -- Per-server 10-band acoustic comfort equalizer profile.
    CREATE TABLE IF NOT EXISTS eq_profiles (
        server_id TEXT NOT NULL PRIMARY KEY,
        preset_id TEXT NOT NULL,
        bands_json TEXT NOT NULL,
        updated_at TEXT NOT NULL DEFAULT (datetime('now'))
    );

    -- Per-server preferred native audio output device.
    CREATE TABLE IF NOT EXISTS audio_output_preferences (
        server_id TEXT NOT NULL PRIMARY KEY,
        device_id TEXT,
        device_name TEXT,
        updated_at TEXT NOT NULL DEFAULT (datetime('now'))
    );

    -- Locally cached lyrics (opt-in external LRCLIB lookup).
    CREATE TABLE IF NOT EXISTS lyrics_cache (
        server_id TEXT NOT NULL DEFAULT '',
        track_id TEXT NOT NULL,
        synced INTEGER NOT NULL DEFAULT 0,
        lines_json TEXT NOT NULL,
        source TEXT NOT NULL,
        fetched_at TEXT NOT NULL DEFAULT (datetime('now')),
        PRIMARY KEY (server_id, track_id)
    );
";

/// DDL for the persistent brute-force brake (`commands::rate_limit`).
/// Kept here (not inlined in the rate limiter) so the table definition lives
/// with the rest of the schema; executed on every connection the rate limiter
/// opens (its own pooled connection, or an in-memory one in tests).
pub const RATE_LIMIT_DDL: &str = "
    CREATE TABLE IF NOT EXISTS rate_limit_state (
        server_id TEXT NOT NULL,
        username TEXT NOT NULL,
        failure_count INTEGER NOT NULL DEFAULT 0,
        lockout_count INTEGER NOT NULL DEFAULT 0,
        lockout_until INTEGER,
        updated_at INTEGER NOT NULL,
        PRIMARY KEY (server_id, username)
    );
";

pub const FTS_SCHEMA: &str = "
    CREATE VIRTUAL TABLE IF NOT EXISTS artists_fts USING fts5(
        server_id UNINDEXED, id UNINDEXED, name
    );
    CREATE VIRTUAL TABLE IF NOT EXISTS albums_fts USING fts5(
        server_id UNINDEXED, id UNINDEXED, name, artist, genre
    );
    CREATE VIRTUAL TABLE IF NOT EXISTS tracks_fts USING fts5(
        server_id UNINDEXED, id UNINDEXED, title, artist, album, genre
    );
    -- Triggers key the FTS rows by `rowid` (aligned to the source table's
    -- rowid) rather than by `WHERE id = ? AND server_id = ?`: those columns
    -- are UNINDEXED in fts5, so each such DELETE scanned the whole FTS table
    -- — O(n) per updated row, O(n^2) per blanket UPDATE. Sync's starred
    -- reconcile alone burned ~11s of a 2000-album run on this.
    -- `migrate_fts_rowid_triggers` re-keys pre-existing FTS content.
    CREATE TRIGGER IF NOT EXISTS artists_fts_insert AFTER INSERT ON artists BEGIN
        INSERT INTO artists_fts(rowid, server_id, id, name) VALUES (new.rowid, new.server_id, new.id, new.name);
    END;
    CREATE TRIGGER IF NOT EXISTS artists_fts_update AFTER UPDATE ON artists BEGIN
        DELETE FROM artists_fts WHERE rowid = old.rowid;
        INSERT INTO artists_fts(rowid, server_id, id, name) VALUES (new.rowid, new.server_id, new.id, new.name);
    END;
    CREATE TRIGGER IF NOT EXISTS artists_fts_delete AFTER DELETE ON artists BEGIN
        DELETE FROM artists_fts WHERE rowid = old.rowid;
    END;
    CREATE TRIGGER IF NOT EXISTS albums_fts_insert AFTER INSERT ON albums BEGIN
        INSERT INTO albums_fts(rowid, server_id, id, name, artist, genre) VALUES (new.rowid, new.server_id, new.id, new.name, new.artist, new.genre);
    END;
    CREATE TRIGGER IF NOT EXISTS albums_fts_update AFTER UPDATE ON albums BEGIN
        DELETE FROM albums_fts WHERE rowid = old.rowid;
        INSERT INTO albums_fts(rowid, server_id, id, name, artist, genre) VALUES (new.rowid, new.server_id, new.id, new.name, new.artist, new.genre);
    END;
    CREATE TRIGGER IF NOT EXISTS albums_fts_delete AFTER DELETE ON albums BEGIN
        DELETE FROM albums_fts WHERE rowid = old.rowid;
    END;
    CREATE TRIGGER IF NOT EXISTS tracks_fts_insert AFTER INSERT ON tracks BEGIN
        INSERT INTO tracks_fts(rowid, server_id, id, title, artist, album, genre) VALUES (new.rowid, new.server_id, new.id, new.title, new.artist, new.album, new.genre);
    END;
    CREATE TRIGGER IF NOT EXISTS tracks_fts_update AFTER UPDATE ON tracks BEGIN
        DELETE FROM tracks_fts WHERE rowid = old.rowid;
        INSERT INTO tracks_fts(rowid, server_id, id, title, artist, album, genre) VALUES (new.rowid, new.server_id, new.id, new.title, new.artist, new.album, new.genre);
    END;
    CREATE TRIGGER IF NOT EXISTS tracks_fts_delete AFTER DELETE ON tracks BEGIN
        DELETE FROM tracks_fts WHERE rowid = old.rowid;
    END;
";

/// Drops the pre-rowid FTS triggers (9 statements). Part of
/// [`migrate_fts_rowid_triggers`]; `FTS_SCHEMA` then recreates them in the
/// rowid-aligned shape.
const FTS_DROP_OLD_TRIGGERS: &str = "
    DROP TRIGGER IF EXISTS artists_fts_insert;
    DROP TRIGGER IF EXISTS artists_fts_update;
    DROP TRIGGER IF EXISTS artists_fts_delete;
    DROP TRIGGER IF EXISTS albums_fts_insert;
    DROP TRIGGER IF EXISTS albums_fts_update;
    DROP TRIGGER IF EXISTS albums_fts_delete;
    DROP TRIGGER IF EXISTS tracks_fts_insert;
    DROP TRIGGER IF EXISTS tracks_fts_update;
    DROP TRIGGER IF EXISTS tracks_fts_delete;
";

/// One-time re-key of existing FTS content to its source rowids, so the
/// rowid-keyed triggers address the right rows. Runs inside
/// [`migrate_fts_rowid_triggers`] after the triggers are swapped.
const FTS_ROWID_REINDEX: &str = "
    DELETE FROM artists_fts;
    INSERT INTO artists_fts(rowid, server_id, id, name)
        SELECT rowid, server_id, id, name FROM artists;
    DELETE FROM albums_fts;
    INSERT INTO albums_fts(rowid, server_id, id, name, artist, genre)
        SELECT rowid, server_id, id, name, artist, genre FROM albums;
    DELETE FROM tracks_fts;
    INSERT INTO tracks_fts(rowid, server_id, id, title, artist, album, genre)
        SELECT rowid, server_id, id, title, artist, album, genre FROM tracks;
";

#[allow(clippy::unwrap_used)]
pub fn in_memory_db() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA secure_delete = ON;",
    )
    .unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute_batch(FTS_SCHEMA).unwrap();
    conn
}

/// True when `table` has a column named `column`.
fn table_has_column(conn: &Connection, table: &str, column: &str) -> AppResult<bool> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let names: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(names.iter().any(|n| n == column))
}

/// True when `table` has a `server_id` column (schema already migrated).
fn table_has_server_id(conn: &Connection, table: &str) -> AppResult<bool> {
    table_has_column(conn, table, "server_id")
}

/// One-shot migration: pre-multi-server schema → `server_id`-scoped schema.
/// Rebuilds PK-changed tables (composite `(server_id, id)`), ALTERs the rest,
/// rebuilds FTS5 tables with a `server_id` column, and repopulates FTS.
/// Atomic (single transaction). Idempotent: no-op when already migrated or
/// when the DB is fresh (tables not yet created).
///
/// All migrated rows start with `server_id = ''` (legacy single-server data);
/// `backfill_legacy_server_id` adopts them for the active server on first auth.
pub fn migrate_server_scoping(conn: &mut Connection) -> AppResult<()> {
    // Fresh DB: no artists table yet — SCHEMA will create migrated shape.
    let table_exists: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'artists'",
        [],
        |r| r.get(0),
    )?;
    if table_exists == 0 {
        return Ok(());
    }
    if table_has_server_id(conn, "artists")? {
        return Ok(());
    }

    tracing::info!(target: "db", "migrating schema to server_id scoping");
    // FK enforcement must be toggled outside any transaction.
    conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
    let result = migrate_server_scoping_tx(conn);
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    result
}

fn migrate_server_scoping_tx(conn: &mut Connection) -> AppResult<()> {
    let tx = conn.transaction()?;

    // 1. ALTER-only tables (no PK change). Skip tables a pre-server_id DB
    //    predates (e.g. `scrobble_queue` added after the first legacy
    //    release) — SCHEMA below creates them with `server_id` in place.
    for table in ["playlist_tracks", "queue_state", "scrobble_queue"] {
        let exists: i64 = tx.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [table],
            |r| r.get(0),
        )?;
        if exists == 0 {
            continue;
        }
        tx.execute(
            &format!("ALTER TABLE {table} ADD COLUMN server_id TEXT NOT NULL DEFAULT ''"),
            [],
        )?;
    }

    // 2. Rebuild tables whose PK must become (server_id, ...).
    tx.execute_batch(
        "CREATE TABLE artists_new (
            server_id TEXT NOT NULL DEFAULT '',
            id TEXT NOT NULL,
            name TEXT NOT NULL,
            album_count INTEGER,
            cover_art TEXT,
            artist_image_url TEXT,
            starred TEXT,
            PRIMARY KEY (server_id, id)
        );
        INSERT INTO artists_new (server_id, id, name, album_count, cover_art, artist_image_url, starred)
            SELECT '', id, name, album_count, cover_art, artist_image_url, starred FROM artists;

        CREATE TABLE albums_new (
            server_id TEXT NOT NULL DEFAULT '',
            id TEXT NOT NULL,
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
            PRIMARY KEY (server_id, id),
            FOREIGN KEY(server_id, artist_id) REFERENCES artists(server_id, id) ON DELETE CASCADE
        );
        INSERT INTO albums_new (server_id, id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred)
            SELECT '', id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred FROM albums;

        CREATE TABLE tracks_new (
            server_id TEXT NOT NULL DEFAULT '',
            id TEXT NOT NULL,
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
            PRIMARY KEY (server_id, id),
            FOREIGN KEY(server_id, album_id) REFERENCES albums(server_id, id) ON DELETE CASCADE,
            FOREIGN KEY(server_id, artist_id) REFERENCES artists(server_id, id) ON DELETE CASCADE
        );
        INSERT INTO tracks_new (server_id, id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred, track_gain, album_gain, track_peak, album_peak)
            SELECT '', id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred, track_gain, album_gain, track_peak, album_peak FROM tracks;

        CREATE TABLE playlists_new (
            server_id TEXT NOT NULL DEFAULT '',
            id TEXT NOT NULL,
            name TEXT NOT NULL,
            comment TEXT,
            owner TEXT,
            song_count INTEGER,
            duration INTEGER,
            created TEXT,
            cover_art TEXT,
            PRIMARY KEY (server_id, id)
        );
        INSERT INTO playlists_new (server_id, id, name, comment, owner, song_count, duration, created, cover_art)
            SELECT '', id, name, comment, owner, song_count, duration, created, cover_art FROM playlists;

        CREATE TABLE track_downloads_new (
            server_id TEXT NOT NULL DEFAULT '',
            track_id TEXT NOT NULL,
            file_path TEXT NOT NULL,
            file_size INTEGER NOT NULL DEFAULT 0,
            downloaded_at TEXT NOT NULL,
            last_played_at TEXT,
            status TEXT NOT NULL DEFAULT 'completed',
            PRIMARY KEY (server_id, track_id),
            FOREIGN KEY(server_id, track_id) REFERENCES tracks(server_id, id) ON DELETE CASCADE
        );
        INSERT INTO track_downloads_new (server_id, track_id, file_path, file_size, downloaded_at, last_played_at, status)
            SELECT '', track_id, file_path, file_size, downloaded_at, last_played_at, status FROM track_downloads;

        CREATE TABLE sync_state_new (
            server_id TEXT NOT NULL DEFAULT '',
            key TEXT NOT NULL,
            value TEXT,
            PRIMARY KEY (server_id, key)
        );
        INSERT INTO sync_state_new (server_id, key, value)
            SELECT '', key, value FROM sync_state;",
    )?;

    tx.execute_batch(
        "DROP TABLE track_downloads;
         DROP TABLE tracks;
         DROP TABLE albums;
         DROP TABLE artists;
         DROP TABLE playlists;
         DROP TABLE sync_state;
         ALTER TABLE artists_new RENAME TO artists;
         ALTER TABLE albums_new RENAME TO albums;
         ALTER TABLE tracks_new RENAME TO tracks;
         ALTER TABLE playlists_new RENAME TO playlists;
         ALTER TABLE track_downloads_new RENAME TO track_downloads;
         ALTER TABLE sync_state_new RENAME TO sync_state;",
    )?;

    // 3. Rebuild FTS tables with server_id + repopulate from base tables.
    //    Base-table FTS triggers were dropped together with their tables above.
    tx.execute_batch(
        "DROP TABLE IF EXISTS artists_fts;
         DROP TABLE IF EXISTS albums_fts;
         DROP TABLE IF EXISTS tracks_fts;
         CREATE VIRTUAL TABLE artists_fts USING fts5(server_id UNINDEXED, id UNINDEXED, name);
         CREATE VIRTUAL TABLE albums_fts USING fts5(server_id UNINDEXED, id UNINDEXED, name, artist, genre);
         CREATE VIRTUAL TABLE tracks_fts USING fts5(server_id UNINDEXED, id UNINDEXED, title, artist, album, genre);
         INSERT INTO artists_fts(server_id, id, name) SELECT server_id, id, name FROM artists;
         INSERT INTO albums_fts(server_id, id, name, artist, genre) SELECT server_id, id, name, artist, genre FROM albums;
         INSERT INTO tracks_fts(server_id, id, title, artist, album, genre) SELECT server_id, id, title, artist, album, genre FROM tracks;",
    )?;

    tx.commit()?;
    Ok(())
}

/// One-shot migration: `queue_state` used to be a single global row
/// (`id INTEGER PRIMARY KEY CHECK (id = 1)`), so saving one server's queue
/// overwrote every other server's. Rebuild it as one row per server
/// (`PRIMARY KEY (server_id)`), dropping the `id` column and its CHECK.
///
/// The existing row keeps its `server_id` verbatim (usually already set by
/// `migrate_server_scoping`'s `''` default, or `''` on pre-multi-server DBs);
/// `''` rows are adopted by the first authenticated server through
/// `backfill_legacy_server_id`, exactly like every other table. No row data
/// is dropped: `track_json`/`queue_index`/`shuffle`/`repeat_mode`/`updated_at`
/// are copied across.
///
/// Idempotent and atomic: no-op on fresh DBs (table absent), on DBs already
/// in the new shape (no `id` column), and when run twice.
pub fn migrate_queue_state_scoping(conn: &mut Connection) -> AppResult<()> {
    let table_exists: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'queue_state'",
        [],
        |r| r.get(0),
    )?;
    if table_exists == 0 {
        return Ok(());
    }
    // New shape: PRIMARY KEY (server_id), no `id` column — nothing to do.
    if !table_has_column(conn, "queue_state", "id")? {
        return Ok(());
    }

    tracing::info!(target: "db", "migrating queue_state to per-server primary key");
    let tx = conn.transaction()?;
    // DBs from before the multi-server schema have no server_id yet (they
    // would normally already be rebuilt by migrate_server_scoping, but do
    // not depend on that ordering).
    if !table_has_column(&tx, "queue_state", "server_id")? {
        tx.execute(
            "ALTER TABLE queue_state ADD COLUMN server_id TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    tx.execute_batch(
        "CREATE TABLE queue_state_new (
            server_id TEXT NOT NULL PRIMARY KEY,
            track_json TEXT,
            queue_index INTEGER NOT NULL DEFAULT -1,
            shuffle INTEGER NOT NULL DEFAULT 0,
            repeat_mode TEXT NOT NULL DEFAULT 'off',
            updated_at TEXT NOT NULL
        );
        INSERT INTO queue_state_new (server_id, track_json, queue_index, shuffle, repeat_mode, updated_at)
            SELECT server_id, track_json, queue_index, shuffle, repeat_mode, updated_at
            FROM queue_state;
        DROP TABLE queue_state;
        ALTER TABLE queue_state_new RENAME TO queue_state;",
    )?;
    tx.commit()?;
    Ok(())
}

/// One-shot migration: swap the FTS maintenance triggers to rowid-keyed
/// deletes and re-key existing FTS content to the source rowids.
///
/// The pre-rowid triggers deleted with `WHERE id = ? AND server_id = ?` —
/// both columns are UNINDEXED in fts5, so every such DELETE was a full scan
/// of the FTS table. Per updated row that's O(n) (blanket
/// `UPDATE ... SET starred = NULL` over 2000 albums measured ~6s), and the
/// sync's per-row upserts paid it too. Rowid-keyed deletes are an index
/// lookup instead.
///
/// Detection: the trigger body itself (`sql NOT LIKE '%old.rowid%'`) —
/// fresh DBs are created rowid-aligned by `FTS_SCHEMA` and skip. Existing
/// DBs: drop old triggers → recreate new ones (FTS_SCHEMA's
/// `IF NOT EXISTS` skips the virtual tables) → re-index content so the
/// triggers address the right rows. Readers never see fts rowids (search
/// joins on stored `server_id, id`), so re-keying is invisible to queries.
pub fn migrate_fts_rowid_triggers(conn: &mut Connection) -> AppResult<()> {
    let has_old: bool = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master
          WHERE type = 'trigger' AND name = 'albums_fts_update'
            AND sql NOT LIKE '%old.rowid%'",
        [],
        |row| row.get::<_, i64>(0),
    )? > 0;
    if !has_old {
        return Ok(());
    }
    conn.execute_batch(FTS_DROP_OLD_TRIGGERS)?;
    conn.execute_batch(FTS_SCHEMA)?;
    conn.execute_batch(FTS_ROWID_REINDEX)?;
    Ok(())
}

/// One-shot migration: add the ticket-17 local play-stat columns to an
/// existing `tracks` table (`play_count`, `last_played_at`).
///
/// - Existing DBs get the columns via ALTER; existing rows backfill to the
///   column defaults (`0` / `NULL`) — no play history existed before.
/// - Fresh DBs skip: the tracks table does not exist yet when this runs
///   (it is created by `SCHEMA` with the columns already in place), and DBs
///   created by a previous post-17 run already have them.
/// - Idempotent: each column is added only when `PRAGMA table_info` shows it
///   missing, so running twice (or on a migrated DB) is a no-op.
/// - Per-server by construction: the columns ride `tracks`, whose PK already
///   includes `server_id` — no separate table.
///
/// MUST run before `SCHEMA` on existing DBs: `SCHEMA` creates
/// `idx_tracks_server_last_played`, which references `last_played_at`.
pub fn migrate_play_stats(conn: &mut Connection) -> AppResult<()> {
    let table_exists: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'tracks'",
        [],
        |r| r.get(0),
    )?;
    if table_exists == 0 {
        return Ok(());
    }
    let mut added = false;
    for (column, ddl) in [
        ("play_count", "INTEGER NOT NULL DEFAULT 0"),
        ("last_played_at", "TEXT"),
    ] {
        if !table_has_column(conn, "tracks", column)? {
            conn.execute(&format!("ALTER TABLE tracks ADD COLUMN {column} {ddl}"), [])?;
            added = true;
        }
    }
    if added {
        tracing::info!(target: "db", "added local play-stat columns to tracks");
    }
    Ok(())
}

/// One-shot migration: ticket 35 `rating` (tracks + albums, `INTEGER`,
/// NULL = unrated) and ticket 36 `smart` (playlists, `INTEGER NOT NULL
/// DEFAULT 0`).
///
/// - Existing DBs get the columns via ALTER; existing rows backfill to the
///   column defaults (NULL / 0) — no ratings existed before.
/// - Fresh DBs skip: the tables do not exist yet when this runs (they are
///   created by `SCHEMA` with the columns already in place).
/// - Idempotent: each column is added only when `PRAGMA table_info` shows it
///   missing, so running twice (or on a migrated DB) is a no-op.
///
/// MUST run before `SCHEMA` on existing DBs, after `migrate_server_scoping`
/// (the table rebuilds must run while the old shape is in place; by the time
/// this adds the columns, the rebuild is already done or skipped).
pub fn migrate_rating_columns(conn: &mut Connection) -> AppResult<()> {
    let mut added = false;
    for (table, column, ddl) in [
        ("tracks", "rating", "INTEGER"),
        ("albums", "rating", "INTEGER"),
        ("playlists", "smart", "INTEGER NOT NULL DEFAULT 0"),
    ] {
        let table_exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [table],
            |r| r.get(0),
        )?;
        if table_exists == 0 {
            continue;
        }
        if !table_has_column(conn, table, column)? {
            conn.execute(
                &format!("ALTER TABLE {table} ADD COLUMN {column} {ddl}"),
                [],
            )?;
            added = true;
        }
    }
    if added {
        tracing::info!(target: "db", "added rating/smart columns (tickets 35/36)");
    }
    Ok(())
}

/// Idempotent migration: OpenSubsonic audio fidelity columns on `tracks`
/// (`bit_depth`, `sampling_rate`, `channel_count`, `suffix`).
pub fn migrate_audio_metadata_columns(conn: &mut Connection) -> AppResult<()> {
    let table_exists: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'tracks'",
        [],
        |r| r.get(0),
    )?;
    if table_exists == 0 {
        return Ok(());
    }
    let mut added = false;
    for (column, ddl) in [
        ("bit_depth", "INTEGER"),
        ("sampling_rate", "INTEGER"),
        ("channel_count", "INTEGER"),
        ("suffix", "TEXT"),
    ] {
        if !table_has_column(conn, "tracks", column)? {
            conn.execute(&format!("ALTER TABLE tracks ADD COLUMN {column} {ddl}"), [])?;
            added = true;
        }
    }
    if added {
        tracing::info!(target: "db", "added OpenSubsonic audio metadata columns to tracks");
    }
    Ok(())
}

/// One-shot migration: give `playlist_tracks` its integrity constraint —
/// one row per `(server_id, playlist_id, position)` (a playlist is an ordered
/// list; the same track may legitimately occupy two slots, so uniqueness is
/// on the *slot*, never on the track).
///
/// - SQLite cannot declare a table-level UNIQUE `DEFERRABLE` (that clause is
///   foreign-key-only here), so the immediate constraint relies on the
///   rowid-order invariant: rows are inserted in ascending position order,
///   which makes `compact_positions`' single-UPDATE renumbering collision-free.
/// - Rows already violating it (legacy gaps/duplicates) are renumbered by
///   `(position, rowid)` order — no row is dropped, order is preserved. The
///   outer ORDER BY also fixes rowid assignment to that sequence, so the
///   rebuilt table starts with the rowid-order invariant intact.
/// - Idempotent: fresh DBs already carry the UNIQUE constraint from SCHEMA
///   (detected via the implicit `origin = 'u'` index) and skip the rebuild.
pub fn migrate_playlist_tracks_uniqueness(conn: &mut Connection) -> AppResult<()> {
    let table_exists: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'playlist_tracks'",
        [],
        |r| r.get(0),
    )?;
    if table_exists == 0 {
        return Ok(());
    }
    let has_unique: i64 = conn.query_row(
        "SELECT COUNT(*) FROM pragma_index_list('playlist_tracks') WHERE origin = 'u'",
        [],
        |r| r.get(0),
    )?;
    if has_unique > 0 {
        return Ok(());
    }

    tracing::info!(target: "db", "rebuilding playlist_tracks with position uniqueness");
    let tx = conn.transaction()?;
    tx.execute_batch(
        "CREATE TABLE playlist_tracks_new (
            server_id TEXT NOT NULL DEFAULT '',
            playlist_id TEXT NOT NULL,
            track_id TEXT NOT NULL,
            position INTEGER NOT NULL,
            UNIQUE (server_id, playlist_id, position)
        );
        INSERT INTO playlist_tracks_new (server_id, playlist_id, track_id, position)
            SELECT server_id, playlist_id, track_id, new_position FROM (
                SELECT server_id, playlist_id, track_id,
                       ROW_NUMBER() OVER (
                           PARTITION BY server_id, playlist_id
                           ORDER BY position, rowid
                       ) - 1 AS new_position,
                       rowid AS old_rowid
                FROM playlist_tracks
            )
            ORDER BY new_position, old_rowid;
        DROP TABLE playlist_tracks;
        ALTER TABLE playlist_tracks_new RENAME TO playlist_tracks;
        CREATE INDEX idx_playlist_tracks_playlist ON playlist_tracks(playlist_id, position);",
    )?;
    tx.commit()?;
    Ok(())
}

/// Claim legacy un-scoped rows (`server_id = ''`) for the active server.
/// One-shot per upgrade: first authenticated server adopts all pre-migration
/// data. Idempotent — later calls find no `''` rows. Call with the active
/// server id after `set_active_server_id`.
pub fn backfill_legacy_server_id(conn: &Connection, sid: &str) -> AppResult<()> {
    if sid.is_empty() {
        return Ok(());
    }
    // Reparent parent AND child rows in one deferred-FK transaction:
    // immediate FK checks would fail halfway (a parent's key changes before
    // its children's do, or vice versa).
    conn.execute_batch("BEGIN; PRAGMA defer_foreign_keys = ON;")?;
    let run = || -> AppResult<()> {
        for table in [
            "artists",
            "albums",
            "tracks",
            "playlists",
            "playlist_tracks",
            "track_downloads",
            "sync_state",
            "queue_state",
            "scrobble_queue",
            "pinned_comforts",
            "eq_profiles",
            "audio_output_preferences",
            "lyrics_cache",
        ] {
            conn.execute(
                &format!("UPDATE {table} SET server_id = ?1 WHERE server_id = ''"),
                [sid],
            )?;
        }
        Ok(())
    };
    match run() {
        Ok(()) => {
            conn.execute_batch("COMMIT;")?;
            Ok(())
        }
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK;");
            Err(e)
        }
    }
}

/// Open (or create) the database at `db_path`: pragmas, every migration in
/// order, then the reader connection. Split from [`init_db`] so tests can
/// build a real file-backed writer+reader pair — an in-memory DB cannot be
/// shared between two connections, which is exactly what the ticket-13
/// two-connection tests need.
pub fn init_db_at(db_path: PathBuf) -> AppResult<DbState> {
    if let Some(app_dir) = db_path.parent() {
        std::fs::create_dir_all(app_dir).unwrap_or_default();
    }
    let mut conn = Connection::open(&db_path)?;

    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA secure_delete = ON;
         PRAGMA journal_mode = WAL;",
    )?;

    // Order matters on legacy (pre-server_id) DBs:
    // 1. ReplayGain columns first — the server_id rebuild SELECT references them.
    // 2. server_id migration — rebuilds tables BEFORE any server_id-only index
    //    in SCHEMA runs (SCHEMA would fail with "no such column").
    // 2b. queue_state per-server PK migration (drops `id` CHECK row).
    // 3. SCHEMA re-run — recreate indexes dropped with rebuilt tables.
    // 4. FTS_SCHEMA — recreate scoped FTS triggers dropped with rebuilt tables.
    // Fresh DBs skip (1), (2) and (2b) via existence checks.
    let tracks_exist = {
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'tracks'",
            [],
            |r| r.get(0),
        )?;
        count > 0
    };
    if tracks_exist {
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
    }

    if let Err(e) = migrate_server_scoping(&mut conn) {
        tracing::error!(target: "db", "server_id migration failed: {}", e);
        return Err(e);
    }
    // Per-server queue isolation: rebuild the single-row `queue_state`
    // (id CHECK) into PRIMARY KEY (server_id). Fresh DBs skip it — SCHEMA
    // below already creates the new shape.
    if let Err(e) = migrate_queue_state_scoping(&mut conn) {
        tracing::error!(target: "db", "queue_state migration failed: {}", e);
        return Err(e);
    }
    // Ticket 17: play-stat columns must exist BEFORE SCHEMA — SCHEMA creates
    // idx_tracks_server_last_played over `last_played_at`. Fresh DBs no-op
    // here (no tracks table yet) and get the columns from SCHEMA itself.
    if let Err(e) = migrate_play_stats(&mut conn) {
        tracing::error!(target: "db", "play-stats migration failed: {}", e);
        return Err(e);
    }
    // Tickets 35/36: rating + smart columns, same slot and rules as above —
    // fresh DBs no-op (SCHEMA carries them), existing DBs get ALTERs.
    if let Err(e) = migrate_rating_columns(&mut conn) {
        tracing::error!(target: "db", "rating/smart migration failed: {}", e);
        return Err(e);
    }
    if let Err(e) = migrate_audio_metadata_columns(&mut conn) {
        tracing::error!(target: "db", "audio metadata migration failed: {}", e);
        return Err(e);
    }
    conn.execute_batch(SCHEMA)?;
    // Ticket 12: legacy `playlist_tracks` tables were created without the
    // position-uniqueness constraint SCHEMA now declares — rebuild them in
    // place (fresh DBs no-op via the SCHEMA-declared UNIQUE detection).
    if let Err(e) = migrate_playlist_tracks_uniqueness(&mut conn) {
        tracing::error!(target: "db", "playlist_tracks migration failed: {}", e);
        return Err(e);
    }
    conn.execute_batch(FTS_SCHEMA)?;
    // FTS trigger swap for pre-rowid DBs (idempotent; fresh ones skip).
    // Failure would leave the FTS content out of step with its source
    // tables, so it is fatal — like the rebuilds above.
    if let Err(e) = migrate_fts_rowid_triggers(&mut conn) {
        tracing::error!(target: "db", "fts rowid trigger migration failed: {}", e);
        return Err(e);
    }
    // Rate-limiter table (commands::rate_limit) — also created by the
    // limiter's own connection; creating it here lets the main connection
    // (e.g. wipe_all_data) see and clear it.
    conn.execute_batch(RATE_LIMIT_DDL)?;

    // P0: strip legacy credential-bearing queue URLs on open (one-shot, idempotent).
    if let Err(e) = migrate_strip_queue_urls(&conn) {
        tracing::warn!(target: "db", "queue URL migration failed: {}", e);
    }

    // Second read-only connection for list/search (WAL: concurrent readers OK).
    // Opened after migrations so it never sees a stale schema.
    let reader = Connection::open_with_flags(
        &db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )?;
    // secure_delete is a per-connection flag: set it on every connection we
    // open so deleted rows are zero-filled instead of left in freelist pages.
    reader.execute_batch("PRAGMA secure_delete = ON;")?;

    // Owner-only file permissions on DB + WAL sidecars (unix).
    restrict_file_permissions(&db_path);

    Ok(DbState {
        conn: Mutex::new(conn),
        reader: Mutex::new(reader),
        path: db_path,
        active: RwLock::new(String::new()),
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

    /// End-to-end on a real file: after `init_db`'s open sequence
    /// (foreign_keys + secure_delete + WAL, then restrict), the database and
    /// its WAL/SHM sidecars must all be owner-only.
    #[test]
    fn db_wal_shm_permissions_owner_only_after_open() {
        let dir = std::env::temp_dir().join(format!("resonance_perm_wal_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("resonance.sqlite");

        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA secure_delete = ON;
             PRAGMA journal_mode = WAL;",
        )
        .unwrap();
        // A write is what actually creates the -wal/-shm sidecars.
        conn.execute_batch("CREATE TABLE t (x INTEGER); INSERT INTO t VALUES (1);")
            .unwrap();
        restrict_file_permissions(&db_path);

        for suffix in ["", "-wal", "-shm"] {
            let mut p = db_path.clone().into_os_string();
            p.push(suffix);
            let path = std::path::Path::new(&p);
            assert!(path.exists(), "expected {path:?} to exist");
            let mode = std::fs::metadata(path).unwrap().permissions().mode();
            assert_eq!(
                mode & 0o777,
                0o600,
                "{path:?} must be 0600, got {:o}",
                mode & 0o777
            );
        }
        drop(conn);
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

    /// Pre-multi-server DDL (schema as of single-server release).
    const LEGACY_SCHEMA: &str = "
        CREATE TABLE artists (
            id TEXT PRIMARY KEY, name TEXT NOT NULL, album_count INTEGER,
            cover_art TEXT, artist_image_url TEXT, starred TEXT
        );
        CREATE TABLE albums (
            id TEXT PRIMARY KEY, name TEXT NOT NULL, artist TEXT NOT NULL,
            artist_id TEXT NOT NULL, song_count INTEGER, duration INTEGER,
            created TEXT, cover_art TEXT, year INTEGER, genre TEXT, starred TEXT,
            FOREIGN KEY(artist_id) REFERENCES artists(id) ON DELETE CASCADE
        );
        CREATE TABLE tracks (
            id TEXT PRIMARY KEY, title TEXT NOT NULL, album TEXT, artist TEXT,
            track INTEGER, year INTEGER, genre TEXT, cover_art TEXT, size INTEGER,
            duration INTEGER NOT NULL, bit_rate INTEGER, path TEXT, album_id TEXT,
            artist_id TEXT, starred TEXT, track_gain REAL, album_gain REAL,
            track_peak REAL, album_peak REAL,
            FOREIGN KEY(album_id) REFERENCES albums(id) ON DELETE CASCADE,
            FOREIGN KEY(artist_id) REFERENCES artists(id) ON DELETE CASCADE
        );
        CREATE TABLE playlists (
            id TEXT PRIMARY KEY, name TEXT NOT NULL, comment TEXT, owner TEXT,
            song_count INTEGER, duration INTEGER, created TEXT, cover_art TEXT
        );
        CREATE TABLE playlist_tracks (
            playlist_id TEXT NOT NULL, track_id TEXT NOT NULL, position INTEGER NOT NULL
        );
        CREATE TABLE track_downloads (
            track_id TEXT PRIMARY KEY, file_path TEXT NOT NULL,
            file_size INTEGER NOT NULL DEFAULT 0, downloaded_at TEXT NOT NULL,
            last_played_at TEXT, status TEXT NOT NULL DEFAULT 'completed',
            FOREIGN KEY(track_id) REFERENCES tracks(id) ON DELETE CASCADE
        );
        CREATE TABLE sync_state (key TEXT PRIMARY KEY, value TEXT);
        CREATE TABLE queue_state (
            id INTEGER PRIMARY KEY CHECK (id = 1), track_json TEXT,
            queue_index INTEGER NOT NULL DEFAULT -1, shuffle INTEGER NOT NULL DEFAULT 0,
            repeat_mode TEXT NOT NULL DEFAULT 'off', updated_at TEXT NOT NULL
        );
        CREATE TABLE scrobble_queue (
            id INTEGER PRIMARY KEY AUTOINCREMENT, track_id TEXT NOT NULL,
            time_ms INTEGER NOT NULL, attempts INTEGER NOT NULL DEFAULT 0,
            next_attempt_at INTEGER NOT NULL
        );
    ";

    /// Regression (found on a real user DB): a single-server-era DB predates
    /// `scrobble_queue`, so `migrate_server_scoping`'s ALTER loop must skip
    /// it — SCHEMA creates the table with `server_id` right after. Mirrors
    /// `init_db`'s exact migration order.
    #[test]
    fn server_scoping_survives_db_without_scrobble_queue() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        let pre_scrobble = LEGACY_SCHEMA
            .split("CREATE TABLE scrobble_queue")
            .next()
            .unwrap();
        conn.execute_batch(pre_scrobble).unwrap();
        conn.execute(
            "INSERT INTO artists (id, name) VALUES ('ar-1', 'Radiohead');",
            [],
        )
        .unwrap();

        migrate_server_scoping(&mut conn).unwrap();
        migrate_queue_state_scoping(&mut conn).unwrap();
        migrate_play_stats(&mut conn).unwrap();
        migrate_rating_columns(&mut conn).unwrap();
        migrate_audio_metadata_columns(&mut conn).unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        migrate_playlist_tracks_uniqueness(&mut conn).unwrap();
        conn.execute_batch(FTS_SCHEMA).unwrap();
        migrate_fts_rowid_triggers(&mut conn).unwrap();

        // scrobble_queue was created by SCHEMA with server_id in place.
        let mut stmt = conn.prepare("PRAGMA table_info(scrobble_queue)").unwrap();
        let cols: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(1))
            .unwrap()
            .flatten()
            .collect();
        assert!(cols.contains(&"server_id".to_string()));
        // Legacy rows carried into the migrated shape.
        let name: String = conn
            .query_row(
                "SELECT name FROM artists WHERE id = 'ar-1' AND server_id = ''",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(name, "Radiohead");
    }

    /// Existing user DBs pick up new indexes through the same path as the
    /// original index set: `init_db` re-runs SCHEMA (with IF NOT EXISTS)
    /// after `migrate_server_scoping`. Verify that end to end, including the
    /// FTS triggers that ride along on every album/track write.
    #[test]
    fn composite_indexes_exist_after_migration() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute_batch(LEGACY_SCHEMA).unwrap();
        conn.execute_batch("INSERT INTO artists (id, name) VALUES ('ar-1', 'Radiohead');")
            .unwrap();

        // Same order as init_db: migrate → play stats → rating/smart → SCHEMA
        // → FTS_SCHEMA.
        migrate_server_scoping(&mut conn).unwrap();
        migrate_play_stats(&mut conn).unwrap();
        migrate_rating_columns(&mut conn).unwrap();
        migrate_audio_metadata_columns(&mut conn).unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        conn.execute_batch(FTS_SCHEMA).unwrap();

        for name in [
            "idx_albums_server_created",
            "idx_albums_server_artist",
            "idx_tracks_server_album",
        ] {
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = ?1",
                    [name],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(count, 1, "index {name} missing after migration");
        }

        // FTS triggers still fire after the SCHEMA re-run: an album inserted
        // post-migration is searchable.
        conn.execute(
            "INSERT INTO albums (id, name, artist, artist_id)
             VALUES ('al-1', 'OK Computer', 'Radiohead', 'ar-1')",
            [],
        )
        .unwrap();
        let hits: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM albums_fts WHERE albums_fts MATCH 'Computer'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            hits, 1,
            "albums_fts trigger must survive the index migration"
        );
    }

    #[test]
    fn same_entity_id_coexists_across_servers() {
        let conn = in_memory_db();
        conn.execute(
            "INSERT INTO artists (server_id, id, name) VALUES ('srv-a', 'ar-1', 'Alpha')
             ON CONFLICT(server_id, id) DO UPDATE SET name = excluded.name",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO artists (server_id, id, name) VALUES ('srv-b', 'ar-1', 'Beta')",
            [],
        )
        .unwrap();
        let name: String = conn
            .query_row(
                "SELECT name FROM artists WHERE server_id = 'srv-a' AND id = 'ar-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(name, "Alpha");
        let name: String = conn
            .query_row(
                "SELECT name FROM artists WHERE server_id = 'srv-b' AND id = 'ar-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(name, "Beta");
        // Scoped queries never see the other server's row
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM artists WHERE server_id = 'srv-c'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
    }

    /// End-to-end: legacy single-server DB → migrate → backfill → scoped reads.
    #[test]
    fn legacy_schema_migrates_backfills_and_scopes() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute_batch(LEGACY_SCHEMA).unwrap();
        conn.execute_batch(
            "INSERT INTO artists (id, name) VALUES ('ar-1', 'Radiohead');
             INSERT INTO albums (id, name, artist, artist_id)
               VALUES ('al-1', 'OK Computer', 'Radiohead', 'ar-1');
             INSERT INTO tracks (id, title, album, artist, duration, album_id, artist_id)
               VALUES ('t1', 'Karma Police', 'OK Computer', 'Radiohead', 200, 'al-1', 'ar-1');
             INSERT INTO playlists (id, name) VALUES ('pl-1', 'Faves');
             INSERT INTO playlist_tracks (playlist_id, track_id, position)
               VALUES ('pl-1', 't1', 0);
             INSERT INTO queue_state (id, track_json, queue_index, shuffle, repeat_mode, updated_at)
               VALUES (1, '[]', -1, 0, 'off', 'now');
             INSERT INTO scrobble_queue (track_id, time_ms, attempts, next_attempt_at)
               VALUES ('t1', 1, 0, 1);
             INSERT INTO sync_state (key, value) VALUES ('last_sync_ts', '123');
             INSERT INTO track_downloads (track_id, file_path, downloaded_at)
               VALUES ('t1', '/x/t1.mp3', 'now');",
        )
        .unwrap();

        // Same order as init_db (migrate BEFORE SCHEMA: server_id-only index
        // would fail; play-stat columns BEFORE SCHEMA: the last_played index
        // would fail; rating/smart BEFORE SCHEMA: search SQL reads a.rating
        // and get_playlists reads playlists.smart).
        migrate_server_scoping(&mut conn).unwrap();
        migrate_play_stats(&mut conn).unwrap();
        migrate_rating_columns(&mut conn).unwrap();
        migrate_audio_metadata_columns(&mut conn).unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        conn.execute_batch(FTS_SCHEMA).unwrap();

        // Pre-backfill: legacy rows are un-scoped ('')
        let sid: String = conn
            .query_row("SELECT server_id FROM artists WHERE id = 'ar-1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(sid, "");

        // First auth adopts everything
        backfill_legacy_server_id(&conn, "srv-a").unwrap();
        for table in [
            "artists",
            "albums",
            "tracks",
            "playlists",
            "playlist_tracks",
            "track_downloads",
            "sync_state",
            "queue_state",
            "scrobble_queue",
        ] {
            let orphans: i64 = conn
                .query_row(
                    &format!("SELECT COUNT(*) FROM {table} WHERE server_id = ''"),
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(orphans, 0, "table {table} still has un-scoped rows");
        }

        // Scoped read: other server sees nothing
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM artists WHERE server_id = 'srv-b'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);

        // FTS search scoped to backfilled server
        let res = crate::queries::search_local_inner(&conn, "srv-a", "Radiohead").unwrap();
        assert_eq!(res.artists.len(), 1);
        let res = crate::queries::search_local_inner(&conn, "srv-b", "Radiohead").unwrap();
        assert!(res.artists.is_empty());

        // Composite FK: same artist id under another server survives cascade
        conn.execute(
            "INSERT INTO artists (server_id, id, name) VALUES ('srv-b', 'ar-1', 'Other')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO albums (server_id, id, name, artist, artist_id)
             VALUES ('srv-b', 'al-1', 'OtherAl', 'Other', 'ar-1')",
            [],
        )
        .unwrap();
        conn.execute(
            "DELETE FROM artists WHERE server_id = 'srv-a' AND id = 'ar-1'",
            [],
        )
        .unwrap();
        let a: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM albums WHERE server_id = 'srv-a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(a, 0, "srv-a album must cascade with its artist");
        let b: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM albums WHERE server_id = 'srv-b'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(b, 1, "srv-b album must survive srv-a cascade");

        // Idempotent: second migrate is a no-op (srv-b row added post-migration survives)
        migrate_server_scoping(&mut conn).unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM artists WHERE server_id = 'srv-b'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM artists WHERE server_id = 'srv-a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
    }

    /// The pre-fix multi-server schema: `queue_state` has a `server_id`
    /// column but is still a single global row (`id CHECK (id = 1)`).
    const LEGACY_QUEUE_SCHEMA: &str = "
        CREATE TABLE artists (server_id TEXT NOT NULL DEFAULT '', id TEXT NOT NULL,
            name TEXT NOT NULL, album_count INTEGER, cover_art TEXT,
            artist_image_url TEXT, starred TEXT, PRIMARY KEY (server_id, id));
        CREATE TABLE queue_state (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            server_id TEXT NOT NULL DEFAULT '',
            track_json TEXT,
            queue_index INTEGER NOT NULL DEFAULT -1,
            shuffle INTEGER NOT NULL DEFAULT 0,
            repeat_mode TEXT NOT NULL DEFAULT 'off',
            updated_at TEXT NOT NULL
        );
    ";

    /// Ticket 03: the `id = 1` global row must be rebuilt into a per-server
    /// primary key with every field preserved.
    #[test]
    fn queue_state_migration_rebuilds_pk_and_preserves_data() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute_batch(LEGACY_QUEUE_SCHEMA).unwrap();
        conn.execute_batch(
            "INSERT INTO queue_state (id, server_id, track_json, queue_index, shuffle, repeat_mode, updated_at)
             VALUES (1, 'srv-a', '[{\"id\":\"t1\"}]', 3, 1, 'all', '2024-06-01 12:00:00');",
        )
        .unwrap();

        migrate_queue_state_scoping(&mut conn).unwrap();

        // `id` (and its CHECK) gone; server_id is the primary key.
        assert!(
            !table_has_column(&conn, "queue_state", "id").unwrap(),
            "id column must be dropped"
        );
        let pk: String = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'queue_state'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        // Column-level (`server_id TEXT NOT NULL PRIMARY KEY`) or table-level
        // (`PRIMARY KEY (server_id)`) — both mean server_id is THE pk.
        assert!(
            pk.to_lowercase().contains("primary key"),
            "queue_state must declare a primary key: {pk}"
        );
        let pk_cols: Vec<String> = {
            let mut stmt = conn.prepare("PRAGMA table_info(queue_state)").unwrap();
            let cols: Vec<String> = stmt
                .query_map([], |r| {
                    let name: String = r.get(1)?;
                    let pk: i32 = r.get(5)?;
                    Ok(if pk > 0 { name } else { String::new() })
                })
                .unwrap()
                .flatten()
                .filter(|n| !n.is_empty())
                .collect();
            cols
        };
        assert_eq!(
            pk_cols,
            vec!["server_id".to_string()],
            "server_id must be the sole primary key column"
        );

        // Data preserved verbatim.
        let (json, idx, shuffle, repeat, updated): (String, i32, i32, String, String) = conn
            .query_row(
                "SELECT track_json, queue_index, shuffle, repeat_mode, updated_at
                 FROM queue_state WHERE server_id = 'srv-a'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(json, "[{\"id\":\"t1\"}]");
        assert_eq!(idx, 3);
        assert_eq!(shuffle, 1);
        assert_eq!(repeat, "all");
        assert_eq!(updated, "2024-06-01 12:00:00");

        // A second server can now hold its own row (was impossible before).
        conn.execute(
            "INSERT INTO queue_state (server_id, track_json, queue_index, shuffle, repeat_mode, updated_at)
             VALUES ('srv-b', '[{\"id\":\"t9\"}]', 0, 0, 'off', 'now')",
            [],
        )
        .unwrap();
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM queue_state", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 2);

        // Idempotent: a second run is a no-op and keeps both rows.
        migrate_queue_state_scoping(&mut conn).unwrap();
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM queue_state", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 2);
    }

    /// Full init_db order on a pre-multi-server DB:
    /// migrate_server_scoping → queue PK migration → SCHEMA → backfill.
    #[test]
    fn queue_state_migrates_from_pre_server_schema() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute_batch(LEGACY_SCHEMA).unwrap();
        conn.execute_batch(
            "INSERT INTO artists (id, name) VALUES ('ar-1', 'Radiohead');
             INSERT INTO queue_state (id, track_json, queue_index, shuffle, repeat_mode, updated_at)
               VALUES (1, '[{\"id\":\"t1\"}]', 1, 0, 'one', 'now');",
        )
        .unwrap();

        // Same order as init_db.
        migrate_server_scoping(&mut conn).unwrap();
        migrate_queue_state_scoping(&mut conn).unwrap();
        migrate_play_stats(&mut conn).unwrap();
        migrate_rating_columns(&mut conn).unwrap();
        migrate_audio_metadata_columns(&mut conn).unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        conn.execute_batch(FTS_SCHEMA).unwrap();

        // Legacy '' row survived the two-step rebuild…
        let sid: String = conn
            .query_row(
                "SELECT server_id FROM queue_state WHERE track_json LIKE '%t1%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(sid, "");

        // …and the first authenticated server adopts it, like every other table.
        backfill_legacy_server_id(&conn, "srv-a").unwrap();
        let (sid, idx): (String, i32) = conn
            .query_row("SELECT server_id, queue_index FROM queue_state", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(sid, "srv-a");
        assert_eq!(idx, 1);
        // Scoped read: another server sees nothing.
        let rows: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM queue_state WHERE server_id = 'srv-b'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rows, 0);
    }

    /// Ticket 12: the composite indexes the browse/favorites plans seek on.
    #[test]
    fn ticket12_composite_indexes_exist() {
        let conn = in_memory_db();
        let mut stmt = conn
            .prepare(
                "SELECT name FROM sqlite_master WHERE type = 'index' AND name IN (
                    'idx_tracks_server_starred',
                    'idx_albums_server_starred',
                    'idx_artists_server_starred',
                    'idx_artists_server_name_nocase',
                    'idx_playlists_server_name_nocase',
                    'idx_albums_server_genre_created',
                    'idx_albums_server_year_created')",
            )
            .unwrap();
        let mut names: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "idx_albums_server_genre_created",
                "idx_albums_server_starred",
                "idx_albums_server_year_created",
                "idx_artists_server_name_nocase",
                "idx_artists_server_starred",
                "idx_playlists_server_name_nocase",
                "idx_tracks_server_starred",
            ],
            "ticket 12 composite indexes missing"
        );
    }

    /// Ticket 17: a pre-17 tracks table (no play columns) gains them through
    /// `migrate_play_stats`, keeps its rows, and only then can SCHEMA create
    /// the recency index. Second run is a no-op (idempotent).
    #[test]
    fn play_stats_migration_adds_columns_and_is_idempotent() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        // The tracks shape BEFORE this ticket: everything SCHEMA declares,
        // minus play_count / last_played_at.
        conn.execute_batch(
            "CREATE TABLE tracks (
                server_id TEXT NOT NULL DEFAULT '',
                id TEXT NOT NULL,
                title TEXT NOT NULL,
                album TEXT, artist TEXT, track INTEGER, year INTEGER, genre TEXT,
                cover_art TEXT, size INTEGER, duration INTEGER NOT NULL,
                bit_rate INTEGER, path TEXT, album_id TEXT, artist_id TEXT,
                starred TEXT, track_gain REAL, album_gain REAL, track_peak REAL,
                album_peak REAL,
                PRIMARY KEY (server_id, id)
             );
             INSERT INTO tracks (server_id, id, title, duration)
             VALUES ('srv-a', 't1', 'A', 180.0);",
        )
        .unwrap();

        migrate_play_stats(&mut conn).unwrap();

        // Existing row backfills to column defaults — no history existed.
        let (count, last): (i64, Option<String>) = conn
            .query_row(
                "SELECT play_count, last_played_at FROM tracks WHERE id = 't1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(count, 0, "play_count must default to 0");
        assert!(last.is_none(), "last_played_at must default to NULL");

        // Idempotent: a second run must not error or touch data.
        migrate_play_stats(&mut conn).unwrap();
        migrate_play_stats(&mut conn).unwrap();

        // With the columns in place, SCHEMA's recency index can be created —
        // the exact order init_db enforces (migrate BEFORE SCHEMA).
        conn.execute_batch(SCHEMA).unwrap();
        let idx: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'index' AND name = 'idx_tracks_server_last_played'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(idx, 1, "recency index must exist after SCHEMA");

        // The migrated columns are live: a play stamp sticks.
        conn.execute(
            "UPDATE tracks SET play_count = play_count + 1, last_played_at = datetime('now')
             WHERE server_id = 'srv-a' AND id = 't1'",
            [],
        )
        .unwrap();
        let (count, last): (i64, Option<String>) = conn
            .query_row(
                "SELECT play_count, last_played_at FROM tracks WHERE id = 't1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(count, 1);
        assert!(last.is_some());
    }

    /// Fresh DBs: no tracks table yet, so the migration is a no-op and the
    /// columns arrive via SCHEMA instead (running it first must not error).
    #[test]
    fn play_stats_migration_skips_db_without_tracks() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_play_stats(&mut conn).unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        let cols: Vec<String> = {
            let mut stmt = conn.prepare("PRAGMA table_info(tracks)").unwrap();
            stmt.query_map([], |r| r.get::<_, String>(1))
                .unwrap()
                .flatten()
                .collect()
        };
        assert!(cols.contains(&"play_count".to_string()));
        assert!(cols.contains(&"last_played_at".to_string()));
    }

    /// Tickets 35/36: existing DBs gain the rating/smart columns via ALTER;
    /// re-runs are idempotent and `smart` lands with its DEFAULT.
    #[test]
    fn rating_migration_adds_columns_idempotently() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE tracks (server_id TEXT NOT NULL DEFAULT '', id TEXT, title TEXT, duration INTEGER DEFAULT 0, PRIMARY KEY (server_id, id));
             CREATE TABLE albums (server_id TEXT NOT NULL DEFAULT '', id TEXT, name TEXT, artist TEXT, artist_id TEXT, PRIMARY KEY (server_id, id));
             CREATE TABLE playlists (server_id TEXT NOT NULL DEFAULT '', id TEXT, name TEXT, PRIMARY KEY (server_id, id));",
        )
        .unwrap();
        migrate_rating_columns(&mut conn).unwrap();
        migrate_rating_columns(&mut conn).unwrap(); // idempotent
        for (table, column) in [
            ("tracks", "rating"),
            ("albums", "rating"),
            ("playlists", "smart"),
        ] {
            assert!(
                table_has_column(&conn, table, column).unwrap(),
                "{table}.{column} missing after migration"
            );
        }
        conn.execute("INSERT INTO playlists (id, name) VALUES ('p', 'n')", [])
            .unwrap();
        let smart: i64 = conn
            .query_row("SELECT smart FROM playlists WHERE id = 'p'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(smart, 0);
    }

    /// Fresh DBs: no tables yet — the migration no-ops without error and
    /// SCHEMA carries the columns instead (same contract as play stats).
    #[test]
    fn rating_migration_skips_db_without_tables() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_rating_columns(&mut conn).unwrap();
        migrate_audio_metadata_columns(&mut conn).unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        let has: bool = table_has_column(&conn, "tracks", "rating").unwrap();
        assert!(has);
    }

    /// Ticket 17 end to end: a pre-multi-server file DB opened through the
    /// real `init_db_at` path lands with play columns + recency index, and
    /// its data survives every migration in order.
    #[test]
    fn legacy_file_db_gains_play_stats_through_init_db_at() {
        let dir = std::env::temp_dir().join(format!("resonance_play17_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("legacy.sqlite");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
            conn.execute_batch(LEGACY_SCHEMA).unwrap();
            conn.execute(
                "INSERT INTO tracks (id, title, duration) VALUES ('t1', 'A', 180.0)",
                [],
            )
            .unwrap();
        } // close — init_db_at reopens as the app would

        let db = init_db_at(path.clone()).unwrap();

        let (count, last): (i64, Option<String>) = {
            let conn = db.conn.lock().unwrap();
            conn.query_row(
                "SELECT play_count, last_played_at FROM tracks WHERE id = 't1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
        };
        assert_eq!(count, 0, "legacy row backfills play_count to 0");
        assert!(last.is_none());
        let idx: i64 = {
            let conn = db.conn.lock().unwrap();
            conn.query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'index' AND name = 'idx_tracks_server_last_played'",
                [],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(idx, 1, "recency index must exist on the migrated legacy DB");
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Ticket 09 upgrade path: a file DB created before `playlist_snapshots`
    /// existed gains the table (and keeps its data) through the `init_db_at`
    /// SCHEMA re-run. The repo has no `user_version` gate — every post-launch
    /// table (e.g. `offline_mutations`) enters through this same `SCHEMA`
    /// re-run, so this is the precedent, not a special case.
    #[test]
    fn pre_snapshot_file_db_gains_playlist_snapshots_through_init_db_at() {
        let dir = std::env::temp_dir().join(format!("resonance_snap09_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pre09.sqlite");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(SCHEMA).unwrap();
            // Exactly the pre-09 schema: everything else, minus the new table.
            conn.execute_batch("DROP TABLE playlist_snapshots;")
                .unwrap();
            conn.execute(
                "INSERT INTO playlists (id, name) VALUES ('p1', 'Saved')",
                [],
            )
            .unwrap();
        }

        let db = init_db_at(path).unwrap();

        let conn = db.conn.lock().unwrap();
        let name: String = conn
            .query_row("SELECT name FROM playlists WHERE id = 'p1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(name, "Saved");
        crate::queries::replace_server_snapshot(&conn, "", "p1", &["a".to_string()]).unwrap();
        assert_eq!(
            crate::queries::get_server_snapshot(&conn, "", "p1").unwrap(),
            Some(vec!["a".to_string()])
        );
        drop(conn);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Fresh schema declares slot uniqueness; the same track in two slots
    /// stays legal, the same *slot* twice does not.
    #[test]
    fn fresh_schema_enforces_playlist_slot_uniqueness() {
        let conn = in_memory_db();
        conn.execute(
            "INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES ('pl-1', 'a', 0)",
            [],
        )
        .unwrap();
        // Same track again at a different slot: legal.
        conn.execute(
            "INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES ('pl-1', 'a', 1)",
            [],
        )
        .unwrap();
        // Same slot twice: rejected — the immediate UNIQUE fires as the row
        // is written (SQLite has no deferrable UNIQUE; safety of multi-row
        // renumbering comes from the rowid-order insertion invariant above).
        let dup = conn.execute(
            "INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES ('pl-1', 'b', 0)",
            [],
        );
        assert!(
            dup.is_err(),
            "duplicate (playlist, position) must be rejected"
        );
    }

    /// Legacy table (no constraint) + a duplicate slot: the migration
    /// rebuilds with uniqueness, renumbers without dropping rows, and is
    /// idempotent.
    #[test]
    fn playlist_tracks_migration_adds_uniqueness_and_renumbers() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE playlist_tracks (
                server_id TEXT NOT NULL DEFAULT '',
                playlist_id TEXT NOT NULL,
                track_id TEXT NOT NULL,
                position INTEGER NOT NULL
            );
            INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES
                ('pl-1', 'a', 0),
                ('pl-1', 'b', 0),
                ('pl-1', 'c', 2);",
        )
        .unwrap();

        migrate_playlist_tracks_uniqueness(&mut conn).unwrap();

        // The constraint now exists…
        let has_unique: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_index_list('playlist_tracks') WHERE origin = 'u'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            has_unique, 1,
            "migration must declare the UNIQUE constraint"
        );

        // …no row was dropped, and slots were renumbered in (position, rowid)
        // order: a=0, b=1, c=2.
        let rows: Vec<(String, i64)> = {
            let mut stmt = conn
                .prepare("SELECT track_id, position FROM playlist_tracks ORDER BY position")
                .unwrap();
            let rows: Vec<(String, i64)> = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .map(|r| r.unwrap())
                .collect();
            rows
        };
        assert_eq!(
            rows,
            vec![("a".into(), 0), ("b".into(), 1), ("c".into(), 2)]
        );

        // Duplicate slots are now rejected.
        let dup = conn.execute(
            "INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES ('pl-1', 'd', 1)",
            [],
        );
        assert!(
            dup.is_err(),
            "post-migration duplicate slot must be rejected"
        );

        // Idempotent: a second run detects the constraint and no-ops.
        migrate_playlist_tracks_uniqueness(&mut conn).unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM playlist_tracks", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 3);
        // The ordering index survived the table swap.
        let idx: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = 'idx_playlist_tracks_playlist'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(idx, 1);
    }

    /// Pre-rowid FTS triggers + drifted content (the legacy shape): the
    /// migration swaps to rowid-keyed triggers, re-keys content to source
    /// rowids, and keeps search joins correct afterwards. Idempotent.
    #[test]
    fn fts_rowid_migration_rekeys_content_and_keeps_search_in_sync() {
        let mut conn = in_memory_db();
        // Downgrade to the legacy trigger shape (id/server_id deletes over
        // UNINDEXED fts5 columns — the O(n²) sync tax this migration fixes).
        conn.execute_batch(&format!(
            "{FTS_DROP_OLD_TRIGGERS}
             CREATE TRIGGER albums_fts_insert AFTER INSERT ON albums BEGIN
                 INSERT INTO albums_fts(server_id, id, name, artist, genre)
                     VALUES (new.server_id, new.id, new.name, new.artist, new.genre);
             END;
             CREATE TRIGGER albums_fts_update AFTER UPDATE ON albums BEGIN
                 DELETE FROM albums_fts WHERE id = old.id AND server_id = old.server_id;
                 INSERT INTO albums_fts(server_id, id, name, artist, genre)
                     VALUES (new.server_id, new.id, new.name, new.artist, new.genre);
             END;
             CREATE TRIGGER albums_fts_delete AFTER DELETE ON albums BEGIN
                 DELETE FROM albums_fts WHERE id = old.id AND server_id = old.server_id;
             END;
             CREATE TRIGGER artists_fts_insert AFTER INSERT ON artists BEGIN
                 INSERT INTO artists_fts(server_id, id, name)
                     VALUES (new.server_id, new.id, new.name);
             END;
             CREATE TRIGGER artists_fts_update AFTER UPDATE ON artists BEGIN
                 DELETE FROM artists_fts WHERE id = old.id AND server_id = old.server_id;
                 INSERT INTO artists_fts(server_id, id, name)
                     VALUES (new.server_id, new.id, new.name);
             END;
             CREATE TRIGGER artists_fts_delete AFTER DELETE ON artists BEGIN
                 DELETE FROM artists_fts WHERE id = old.id AND server_id = old.server_id;
             END;
             CREATE TRIGGER tracks_fts_insert AFTER INSERT ON tracks BEGIN
                 INSERT INTO tracks_fts(server_id, id, title, artist, album, genre)
                     VALUES (new.server_id, new.id, new.title, new.artist, new.album, new.genre);
             END;
             CREATE TRIGGER tracks_fts_update AFTER UPDATE ON tracks BEGIN
                 DELETE FROM tracks_fts WHERE id = old.id AND server_id = old.server_id;
                 INSERT INTO tracks_fts(server_id, id, title, artist, album, genre)
                     VALUES (new.server_id, new.id, new.title, new.artist, new.album, new.genre);
             END;
             CREATE TRIGGER tracks_fts_delete AFTER DELETE ON tracks BEGIN
                 DELETE FROM tracks_fts WHERE id = old.id AND server_id = old.server_id;
             END;"
        ))
        .unwrap();

        // Populate through the legacy triggers, then simulate what a table
        // rebuild (e.g. server-scoping) leaves behind: source rowids compact
        // while FTS content keeps its old keys.
        conn.execute_batch(
            "INSERT INTO artists (server_id, id, name) VALUES ('s1', 'ar-1', 'Radiohead');
             INSERT INTO albums (server_id, id, name, artist, artist_id, genre) VALUES
                ('s1', 'al-1', 'OK Computer', 'Radiohead', 'ar-1', 'Rock'),
                ('s1', 'al-2', 'Homogenic', 'Björk', 'ar-1', 'Electronic');
             INSERT INTO tracks (server_id, id, title, artist, album, album_id, artist_id, duration)
                VALUES ('s1', 'tr-1', 'Airbag', 'Radiohead', 'OK Computer', 'al-1', 'ar-1', 280);
             DELETE FROM albums_fts;
             INSERT INTO albums_fts(rowid, server_id, id, name, artist, genre) VALUES
                (10, 's1', 'al-1', 'OK Computer', 'Radiohead', 'Rock'),
                (11, 's1', 'al-2', 'Homogenic', 'Björk', 'Electronic');
             DELETE FROM artists_fts;
             INSERT INTO artists_fts(rowid, server_id, id, name) VALUES (10, 's1', 'ar-1', 'Radiohead');
             DELETE FROM tracks_fts;
             INSERT INTO tracks_fts(rowid, server_id, id, title, artist, album, genre)
                VALUES (10, 's1', 'tr-1', 'Airbag', 'Radiohead', 'OK Computer', NULL);",
        )
        .unwrap();

        // Pre-state: drifted (fts rowid 1 must not be source rowid 1's album).
        let drifted: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM albums a
                   LEFT JOIN albums_fts f ON f.rowid = a.rowid
                  WHERE f.rowid IS NULL OR f.id != a.id",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(drifted > 0, "test must start from drifted FTS content");

        migrate_fts_rowid_triggers(&mut conn).unwrap();

        // Triggers are the rowid shape now (the migration's detection key).
        let trigger_sql: String = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'trigger' AND name = 'albums_fts_update'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(trigger_sql.contains("old.rowid"));

        // Content re-keyed: every source rowid maps to its own fts row, no
        // orphans, counts match — for all three tables.
        for (src, fts) in [
            ("artists", "artists_fts"),
            ("albums", "albums_fts"),
            ("tracks", "tracks_fts"),
        ] {
            let mismatch: i64 = conn
                .query_row(
                    &format!(
                        "SELECT COUNT(*) FROM {src} s
                           LEFT JOIN {fts} f ON f.rowid = s.rowid
                          WHERE f.rowid IS NULL OR f.id != s.id"
                    ),
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(mismatch, 0, "{src}: FTS rows must sit on source rowids");
            let orphan: i64 = conn
                .query_row(
                    &format!(
                        "SELECT COUNT(*) FROM {fts} f
                           LEFT JOIN {src} s ON s.rowid = f.rowid
                          WHERE s.rowid IS NULL"
                    ),
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(orphan, 0, "{src}: no orphan FTS rows");
            let (ns, nf): (i64, i64) = {
                let a: i64 = conn
                    .query_row(&format!("SELECT COUNT(*) FROM {src}"), [], |r| r.get(0))
                    .unwrap();
                let b: i64 = conn
                    .query_row(&format!("SELECT COUNT(*) FROM {fts}"), [], |r| r.get(0))
                    .unwrap();
                (a, b)
            };
            assert_eq!(ns, nf, "{src}: counts must match");
        }

        // Post-migration maintenance stays correct: a blanket update (the
        // statement class that used to cost O(n²)) replaces, not duplicates.
        conn.execute("UPDATE albums SET starred = '2024-06-01'", [])
            .unwrap();
        let (albums, fts_rows): (i64, i64) = (
            conn.query_row("SELECT COUNT(*) FROM albums", [], |r| r.get(0))
                .unwrap(),
            conn.query_row("SELECT COUNT(*) FROM albums_fts", [], |r| r.get(0))
                .unwrap(),
        );
        assert_eq!(
            (albums, fts_rows),
            (2, 2),
            "update must replace FTS rows in place"
        );
        // …and search-style joins still find them.
        let hit: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM albums_fts f
                   JOIN albums a ON a.server_id = f.server_id AND a.id = f.id
                  WHERE albums_fts MATCH 'homogenic'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(hit, 1);

        // Deletes clean up after themselves.
        conn.execute("DELETE FROM albums WHERE id = 'al-2'", [])
            .unwrap();
        let (albums, fts_rows): (i64, i64) = (
            conn.query_row("SELECT COUNT(*) FROM albums", [], |r| r.get(0))
                .unwrap(),
            conn.query_row("SELECT COUNT(*) FROM albums_fts", [], |r| r.get(0))
                .unwrap(),
        );
        assert_eq!((albums, fts_rows), (1, 1));

        // Idempotent: the new trigger body short-circuits the detection.
        migrate_fts_rowid_triggers(&mut conn).unwrap();
        let fts_rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM albums_fts", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fts_rows, 1);
    }

    /// Fresh DBs must land directly in the new shape (SCHEMA, no migration).
    #[test]
    fn fresh_db_queue_state_is_per_server() {
        let conn = in_memory_db();
        assert!(!table_has_column(&conn, "queue_state", "id").unwrap());
        conn.execute(
            "INSERT INTO queue_state (server_id, track_json, queue_index, updated_at)
             VALUES ('srv-a', '[]', 0, 'now')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO queue_state (server_id, track_json, queue_index, updated_at)
             VALUES ('srv-b', '[]', 1, 'now')",
            [],
        )
        .unwrap();
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM queue_state", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 2);
        // Re-running SCHEMA (as init_db does on every open) must not touch data.
        conn.execute_batch(SCHEMA).unwrap();
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM queue_state", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 2);
    }

    /// `PRAGMA secure_delete = ON` is set on every connection we open —
    /// deletes must zero-fill pages instead of leaving text in freelist pages.
    #[test]
    fn secure_delete_enabled_on_open() {
        let conn = in_memory_db();
        let secure: i64 = conn
            .query_row("PRAGMA secure_delete", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            secure, 1,
            "secure_delete must be ON on in-memory connections"
        );

        // Same pragma batch the file-backed connections get in init_db.
        let dir = std::env::temp_dir().join(format!("resonance_secure_del_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("db.sqlite");
        let file = Connection::open(&path).unwrap();
        file.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA secure_delete = ON;
             PRAGMA journal_mode = WAL;",
        )
        .unwrap();
        let secure: i64 = file
            .query_row("PRAGMA secure_delete", [], |r| r.get(0))
            .unwrap();
        assert_eq!(secure, 1, "secure_delete must be ON on file connections");
        drop(file);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The rate-limiter table ships with the schema module.
    #[test]
    fn rate_limit_ddl_creates_scoped_table() {
        let conn = in_memory_db();
        conn.execute_batch(RATE_LIMIT_DDL).unwrap();
        conn.execute_batch(
            "INSERT INTO rate_limit_state (server_id, username, failure_count, lockout_count, updated_at)
             VALUES ('srv-a', 'alice', 3, 1, 0)",
        )
        .unwrap();
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM rate_limit_state", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 1);
    }
}

/// One-shot migration: strip credential-bearing `url` fields from persisted queue JSON.
/// Safe to run on every open — no-ops when nothing to rewrite. Handles every
/// per-server row (queue_state has one row per server since ticket 03).
pub fn migrate_strip_queue_urls(conn: &rusqlite::Connection) -> AppResult<()> {
    let rows: Vec<(String, String)> = {
        let mut stmt = conn.prepare(
            "SELECT server_id, track_json FROM queue_state WHERE track_json IS NOT NULL",
        )?;
        let rows = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        rows
    };

    for (server_id, raw) in rows {
        if raw.is_empty() || raw == "[]" {
            continue;
        }

        // Legacy rows may embed full stream URLs with u/t/s — re-parse drops unknown `url`.
        let tracks: Vec<QueuedTrackDto> = serde_json::from_str(&raw).map_err(|e| {
            crate::error::AppError::Database(format!("Malformed queue JSON: {}", e))
        })?;

        let cleaned = serde_json::to_string(&tracks)
            .map_err(|e| crate::error::AppError::Database(e.to_string()))?;

        if cleaned != raw {
            conn.execute(
                "UPDATE queue_state SET track_json = ?1 WHERE server_id = ?2",
                rusqlite::params![cleaned, server_id],
            )?;
            tracing::info!(target: "queue", "stripped credential URLs from persisted queue");
        }
    }
    Ok(())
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
