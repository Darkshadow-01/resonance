-- Resonance local store schema v1 (SQLite WAL + FTS5)
-- Pragmas applied at open time in db.rs:
--   journal_mode = WAL
--   synchronous = NORMAL
--   foreign_keys = ON
--   mmap_size = 67108864
--   cache_size = -16000
--   temp_store = MEMORY

CREATE TABLE IF NOT EXISTS schema_migrations (
    version     INTEGER PRIMARY KEY,
    applied_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS servers (
    id              TEXT PRIMARY KEY,
    url             TEXT NOT NULL,
    username        TEXT NOT NULL,
    open_subsonic   INTEGER NOT NULL DEFAULT 0,
    capabilities_json TEXT NOT NULL DEFAULT '{}',
    last_active_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS artists (
    id              TEXT NOT NULL,
    server_id       TEXT NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    name            TEXT NOT NULL,
    sort_name       TEXT NOT NULL,
    album_count     INTEGER NOT NULL DEFAULT 0,
    cover_art_id    TEXT,
    starred_at_ms   INTEGER,
    PRIMARY KEY (server_id, id)
);
CREATE INDEX IF NOT EXISTS idx_artists_sort ON artists(server_id, sort_name, id);

CREATE TABLE IF NOT EXISTS albums (
    id              TEXT NOT NULL,
    server_id       TEXT NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    name            TEXT NOT NULL,
    sort_name       TEXT NOT NULL,
    artist          TEXT NOT NULL,
    artist_id       TEXT,
    year            INTEGER,
    genre           TEXT,
    track_count     INTEGER NOT NULL DEFAULT 0,
    duration_ms     INTEGER NOT NULL DEFAULT 0,
    cover_art_id    TEXT,
    starred_at_ms   INTEGER,
    created_at_ms   INTEGER NOT NULL,
    PRIMARY KEY (server_id, id)
);
CREATE INDEX IF NOT EXISTS idx_albums_sort_name ON albums(server_id, sort_name, id);
CREATE INDEX IF NOT EXISTS idx_albums_created ON albums(server_id, created_at_ms DESC, id);
CREATE INDEX IF NOT EXISTS idx_albums_artist ON albums(server_id, artist_id, year, id);
CREATE INDEX IF NOT EXISTS idx_albums_genre ON albums(server_id, genre, sort_name, id);

CREATE TABLE IF NOT EXISTS tracks (
    id              TEXT NOT NULL,
    server_id       TEXT NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    title           TEXT NOT NULL,
    artist          TEXT NOT NULL,
    artist_id       TEXT,
    album           TEXT NOT NULL,
    album_id        TEXT,
    track_number    INTEGER,
    disc_number     INTEGER,
    year            INTEGER,
    genre           TEXT,
    duration_ms     INTEGER NOT NULL,
    cover_art_id    TEXT,
    codec           TEXT NOT NULL,
    bitrate_kbps    INTEGER,
    sample_rate_hz  INTEGER,
    bit_depth       INTEGER,
    channels        INTEGER,
    file_size_bytes INTEGER,
    starred_at_ms   INTEGER,
    rating          INTEGER,
    rg_track_gain   REAL,
    rg_track_peak   REAL,
    rg_album_gain   REAL,
    rg_album_peak   REAL,
    PRIMARY KEY (server_id, id)
);
CREATE INDEX IF NOT EXISTS idx_tracks_album ON tracks(server_id, album_id, disc_number, track_number, id);
CREATE INDEX IF NOT EXISTS idx_tracks_starred ON tracks(server_id, starred_at_ms DESC) WHERE starred_at_ms IS NOT NULL;

CREATE VIRTUAL TABLE IF NOT EXISTS fts_library USING fts5(
    server_id UNINDEXED,
    entity_kind UNINDEXED,
    entity_id UNINDEXED,
    title,
    subtitle,
    tokenize = 'unicode61 remove_diacritics 2'
);

CREATE TABLE IF NOT EXISTS playlists (
    id              TEXT NOT NULL,
    server_id       TEXT NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    name            TEXT NOT NULL,
    comment         TEXT,
    owner           TEXT,
    track_count     INTEGER NOT NULL DEFAULT 0,
    duration_ms     INTEGER NOT NULL DEFAULT 0,
    cover_art_id    TEXT,
    updated_at_ms   INTEGER NOT NULL,
    PRIMARY KEY (server_id, id)
);

CREATE TABLE IF NOT EXISTS playlist_tracks (
    server_id       TEXT NOT NULL,
    playlist_id     TEXT NOT NULL,
    position        INTEGER NOT NULL,
    track_id        TEXT NOT NULL,
    PRIMARY KEY (server_id, playlist_id, position),
    FOREIGN KEY (server_id, playlist_id) REFERENCES playlists(server_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS play_history (
    server_id       TEXT NOT NULL,
    track_id        TEXT NOT NULL,
    play_count      INTEGER NOT NULL DEFAULT 0,
    last_played_ms  INTEGER NOT NULL,
    PRIMARY KEY (server_id, track_id)
);
CREATE INDEX IF NOT EXISTS idx_history_recent ON play_history(server_id, last_played_ms DESC);

-- Reference-counted downloads ledger.
-- Tracks are evicted by LRU only when no active pin exists in `download_pins`.
CREATE TABLE IF NOT EXISTS downloads (
    server_id       TEXT NOT NULL,
    track_id        TEXT NOT NULL,
    state           TEXT NOT NULL CHECK (state IN ('queued', 'downloading', 'complete', 'failed')),
    part_path       TEXT NOT NULL,
    final_path      TEXT,
    expected_bytes  INTEGER,
    downloaded_bytes INTEGER NOT NULL DEFAULT 0,
    sha256_hex      TEXT,
    last_accessed_ms INTEGER NOT NULL,
    completed_at_ms INTEGER,
    PRIMARY KEY (server_id, track_id)
);
CREATE INDEX IF NOT EXISTS idx_downloads_lru ON downloads(last_accessed_ms ASC) WHERE state = 'complete';

CREATE TABLE IF NOT EXISTS download_pins (
    server_id       TEXT NOT NULL,
    track_id        TEXT NOT NULL,
    pin_kind        TEXT NOT NULL CHECK (pin_kind IN ('track', 'album', 'playlist')),
    pin_entity_id   TEXT NOT NULL,
    created_at_ms   INTEGER NOT NULL,
    PRIMARY KEY (server_id, track_id, pin_kind, pin_entity_id)
);

CREATE TABLE IF NOT EXISTS eq_profiles (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    mode            TEXT NOT NULL CHECK (mode IN ('simple', 'parametric')),
    enabled         INTEGER NOT NULL DEFAULT 0,
    auto_preamp     INTEGER NOT NULL DEFAULT 1,
    preamp_db       REAL NOT NULL DEFAULT 0.0,
    bands_json      TEXT NOT NULL,
    updated_hlc     INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS output_rules (
    id              TEXT PRIMARY KEY,
    transport_pattern TEXT NOT NULL,
    device_pattern  TEXT NOT NULL,
    eq_profile_id   TEXT NOT NULL REFERENCES eq_profiles(id) ON DELETE CASCADE,
    replay_gain_mode TEXT,
    updated_hlc     INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS sync_state (
    server_id       TEXT PRIMARY KEY,
    last_full_sync_ms INTEGER,
    delta_cursor    TEXT,
    queue_json      TEXT,
    continuity_hlc  INTEGER NOT NULL DEFAULT 0,
    active_device_id TEXT
);

-- Durable FIFO outbox for offline stars, ratings, playlist edits, and scrobbles.
CREATE TABLE IF NOT EXISTS outbox (
    seq             INTEGER PRIMARY KEY AUTOINCREMENT,
    idempotency_key TEXT NOT NULL UNIQUE,
    server_id       TEXT NOT NULL,
    op_kind         TEXT NOT NULL,
    payload_json    TEXT NOT NULL,
    attempts        INTEGER NOT NULL DEFAULT 0,
    next_retry_ms   INTEGER NOT NULL,
    created_at_ms   INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_outbox_due ON outbox(server_id, next_retry_ms, seq);
