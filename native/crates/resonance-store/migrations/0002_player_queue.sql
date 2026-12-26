-- Durable local playback queue (state + local track metadata/paths).

CREATE TABLE IF NOT EXISTS player_queue_state (
    id             INTEGER PRIMARY KEY CHECK (id = 1),
    state_json     TEXT NOT NULL,
    updated_at_ms  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS player_queue_tracks (
    track_id            TEXT PRIMARY KEY,
    title               TEXT NOT NULL,
    artist              TEXT NOT NULL,
    album               TEXT NOT NULL,
    cover_art_id        TEXT,
    duration_ms         INTEGER NOT NULL,
    path                TEXT NOT NULL,
    hint_ext            TEXT,
    replay_gain_linear  REAL NOT NULL DEFAULT 1.0
);
