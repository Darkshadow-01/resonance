//! Tauri wrappers for the durable offline outbox.
//!
//! The behaviour lives in `resonance_core::outbox`; this module only resolves
//! the active server, takes the DB lock and returns core's report.

use crate::auth::AuthState;
use crate::db::DbState;
use crate::error::{AppError, AppResult};
use crate::subsonic_client::SubsonicClient;
use resonance_core::outbox::{self, FlushReport};
use tauri::State;

fn lock_conn(db: &DbState) -> AppResult<std::sync::MutexGuard<'_, rusqlite::Connection>> {
    db.conn.lock().map_err(|e| AppError::System(e.to_string()))
}

/// Durable enqueue (Tauri). `server_id` is derived from the ACTIVE server —
/// the frontend cannot redirect a mutation onto another server's outbox.
/// Async (ticket 13): queued from hot UI paths (star/playlist toggles).
#[tauri::command]
pub async fn enqueue_mutation(
    db: State<'_, DbState>,
    entity_type: String,
    entity_id: String,
    op_type: String,
    payload: String,
) -> AppResult<i64> {
    let sid = db.active_server_id()?;
    let mut conn = lock_conn(&db)?;
    outbox::enqueue_mutation_inner(
        &mut conn,
        &sid,
        &entity_type,
        &entity_id,
        &op_type,
        &payload,
    )
}

/// Drop all queued mutations for one server (switch/logout/remove/wipe).
#[tauri::command]
pub async fn clear_mutations_for_server(
    db: State<'_, DbState>,
    server_id: String,
) -> AppResult<usize> {
    let conn = lock_conn(&db)?;
    outbox::clear_for_server(&conn, &server_id)
}

/// Flush (Tauri). Only the ACTIVE server's outbox can be flushed — auth is
/// per-active-server; a mismatched `server_id` argument is ignored.
#[tauri::command]
pub async fn flush_pending_mutations(
    db: State<'_, DbState>,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
    server_id: Option<String>,
) -> AppResult<FlushReport> {
    let auth = auth_state.get()?;
    let sid = auth.server_id();
    if let Some(requested) = server_id {
        if requested != sid {
            tracing::warn!(
                target: "offline_outbox",
                "flush requested for non-active server, ignoring"
            );
            return Ok(FlushReport::default());
        }
    }
    outbox::flush_inner(&db.conn, &*client, &auth).await
}
