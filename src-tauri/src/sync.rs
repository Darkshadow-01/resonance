use crate::commands::sync::AuthState;
use crate::db::DbState;
use crate::error::AppResult;
use crate::subsonic_client::SubsonicClient;
use crate::sync_engine::SyncEngine;
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub async fn start_sync(
    db_state: State<'_, DbState>,
    auth_state: State<'_, AuthState>,
    app_handle: AppHandle,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    let client = SubsonicClient::new();
    let engine = SyncEngine::new(&client, &auth);

    let conn = &db_state.conn;
    engine
        .sync_all(conn, &|msg| {
            app_handle.emit("sync-progress", msg).unwrap_or_default();
        })
        .await
}
