//! Thin Tauri adapters over `resonance_core::listening_history`, which owns
//! scrobble eligibility, the retry queue and flush policy.

use crate::auth::AuthState;
use crate::db::DbState;
use crate::error::AppResult;
use crate::subsonic_client::SubsonicClient;
use resonance_core::listening_history;
use tauri::State;

/// The Last.fm eligibility threshold (seconds) for a track duration, or
/// `None` when it is too short to ever count. Pure: the rule lives in core.
#[tauri::command]
pub fn scrobble_threshold(duration: f64) -> Option<f64> {
    listening_history::scrobble_threshold(duration)
}

/// Now Playing notification (submission=false). Not queued — non-critical.
#[tauri::command]
pub async fn now_playing(
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
    track_id: String,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    listening_history::now_playing(&*client, &auth, &track_id).await;
    Ok(())
}

/// Enqueue a scrobble and immediately attempt a flush.
#[tauri::command]
pub async fn submit_scrobble(
    db: State<'_, DbState>,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
    track_id: String,
    time_ms: i64,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    listening_history::submit_scrobble(&db.conn, &*client, &auth, &track_id, time_ms).await
}

/// Queue a scrobble without a network attempt (offline playback).
#[tauri::command]
pub async fn queue_scrobble(
    db: State<'_, DbState>,
    auth_state: State<'_, AuthState>,
    track_id: String,
    time_ms: i64,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    let conn = db
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    listening_history::enqueue_scrobble(&conn, &auth.server_id(), &track_id, time_ms)
}

/// Flush due scrobbles (call on startup / periodically).
#[tauri::command]
pub async fn flush_scrobbles(
    db: State<'_, DbState>,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    let _ = listening_history::flush_scrobbles(&db.conn, &*client, &auth).await;
    Ok(())
}
