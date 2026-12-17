//! Thin Tauri adapters over `resonance_core::listening_history`, which owns
//! local play recording and server-stat reconciliation.

use crate::db::DbState;
use crate::error::{AppError, AppResult};
use resonance_core::listening_history;
use tauri::State;

pub use resonance_core::listening_history::PlayStat;

/// Record one local play of `track_id`.
#[tauri::command]
pub async fn record_playback(
    db: State<'_, DbState>,
    track_id: String,
    duration: f64,
    position: f64,
) -> AppResult<bool> {
    let sid = db.active_server_id()?;
    let conn = db
        .conn
        .lock()
        .map_err(|e| AppError::System(e.to_string()))?;
    listening_history::record_playback(&conn, &sid, &track_id, duration, position)
}

/// Reconcile server-side play stats into the local library.
#[tauri::command]
pub async fn apply_server_play_stats(
    db: State<'_, DbState>,
    stats: Vec<PlayStat>,
) -> AppResult<usize> {
    let sid = db.active_server_id()?;
    let conn = db
        .conn
        .lock()
        .map_err(|e| AppError::System(e.to_string()))?;
    listening_history::apply_server_play_stats(&conn, &sid, &stats)
}
