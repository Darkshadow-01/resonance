use crate::db::map_db_err;
use resonance_domain::{AppError, AppResult, ErrorCode, QueueState};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueueTrackRecord {
    pub track_id: String,
    pub server_id: Option<String>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover_art_id: Option<String>,
    pub duration_ms: u64,
    pub path: String,
    pub hint_ext: Option<String>,
    pub replay_gain_linear: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PersistedQueue {
    pub state: QueueState,
    pub tracks: Vec<QueueTrackRecord>,
}

pub fn load_player_queue(conn: &Connection) -> AppResult<Option<PersistedQueue>> {
    let state_json: Option<String> = conn
        .query_row(
            "SELECT state_json FROM player_queue_state WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(map_db_err)?;
    let Some(state_json) = state_json else {
        return Ok(None);
    };
    let state: QueueState = serde_json::from_str(&state_json).map_err(|err| {
        AppError::new(
            ErrorCode::Storage,
            format!("invalid persisted queue state: {err}"),
            false,
        )
    })?;
    let mut stmt = conn
        .prepare_cached(
            "SELECT track_id, title, artist, album, cover_art_id, duration_ms, path, hint_ext, replay_gain_linear, server_id
             FROM player_queue_tracks",
        )
        .map_err(map_db_err)?;
    let tracks = stmt
        .query_map([], |row| {
            Ok(QueueTrackRecord {
                track_id: row.get(0)?,
                title: row.get(1)?,
                artist: row.get(2)?,
                album: row.get(3)?,
                cover_art_id: row.get(4)?,
                duration_ms: row.get::<_, i64>(5)?.max(0) as u64,
                path: row.get(6)?,
                hint_ext: row.get(7)?,
                replay_gain_linear: row.get::<_, f64>(8)? as f32,
                server_id: row.get(9)?,
            })
        })
        .map_err(map_db_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(map_db_err)?;
    Ok(Some(PersistedQueue { state, tracks }))
}

pub fn write_player_queue(
    conn: &mut Connection,
    state: &QueueState,
    tracks: &[QueueTrackRecord],
) -> AppResult<()> {
    let state_json = serde_json::to_string(state).map_err(|err| {
        AppError::new(
            ErrorCode::Storage,
            format!("unable to serialize queue state: {err}"),
            false,
        )
    })?;
    let now_ms = now_ms();
    let tx = conn.transaction().map_err(map_db_err)?;
    tx.execute("DELETE FROM player_queue_tracks", [])
        .map_err(map_db_err)?;
    {
        let mut stmt = tx
            .prepare_cached(
                "INSERT INTO player_queue_tracks
                 (track_id, title, artist, album, cover_art_id, duration_ms, path, hint_ext, replay_gain_linear, server_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )
            .map_err(map_db_err)?;
        for track in tracks {
            stmt.execute(params![
                track.track_id,
                track.title,
                track.artist,
                track.album,
                track.cover_art_id,
                track.duration_ms as i64,
                track.path,
                track.hint_ext,
                f64::from(track.replay_gain_linear),
                track.server_id,
            ])
            .map_err(map_db_err)?;
        }
    }
    tx.execute(
        "INSERT INTO player_queue_state (id, state_json, updated_at_ms)
         VALUES (1, ?1, ?2)
         ON CONFLICT(id) DO UPDATE SET
           state_json = excluded.state_json,
           updated_at_ms = excluded.updated_at_ms",
        params![state_json, now_ms],
    )
    .map_err(map_db_err)?;
    tx.commit().map_err(map_db_err)
}

pub fn write_player_queue_state(conn: &Connection, state: &QueueState) -> AppResult<()> {
    let state_json = serde_json::to_string(state).map_err(|err| {
        AppError::new(
            ErrorCode::Storage,
            format!("unable to serialize queue state: {err}"),
            false,
        )
    })?;
    conn.execute(
        "INSERT INTO player_queue_state (id, state_json, updated_at_ms)
         VALUES (1, ?1, ?2)
         ON CONFLICT(id) DO UPDATE SET
           state_json = excluded.state_json,
           updated_at_ms = excluded.updated_at_ms",
        params![state_json, now_ms()],
    )
    .map_err(map_db_err)?;
    Ok(())
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
