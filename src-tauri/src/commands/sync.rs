use crate::db::DbState;
use crate::error::AppResult;
use crate::subsonic_client::{AuthConfig, SubsonicClient};
use crate::sync_engine::{DeltaSyncResult, SyncEngine};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State};

pub struct AuthState {
    pub inner: Mutex<Option<AuthConfig>>,
}

#[allow(clippy::new_without_default)]
impl AuthState {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(None),
        }
    }

    pub fn get(&self) -> AppResult<AuthConfig> {
        self.inner
            .lock()
            .map_err(|e| crate::error::AppError::System(e.to_string()))?
            .clone()
            .ok_or_else(|| crate::error::AppError::Authentication("Not authenticated".into()))
    }
}

#[tauri::command]
pub async fn update_auth(
    auth_state: State<'_, AuthState>,
    server_url: String,
    username: String,
    token: String,
    salt: String,
) -> AppResult<()> {
    let auth = AuthConfig {
        server_url,
        username,
        token,
        salt,
    };
    let mut inner = auth_state
        .inner
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    *inner = Some(auth);
    Ok(())
}

#[tauri::command]
pub async fn run_delta_sync(
    db: State<'_, DbState>,
    auth_state: State<'_, AuthState>,
) -> AppResult<DeltaSyncResult> {
    let auth = auth_state.get()?;
    let client = SubsonicClient::new();
    let engine = SyncEngine::new(&client, &auth);

    let result = engine
        .delta_sync(&db.conn, &|msg| {
            tracing::info!(target: "sync", "{}", msg);
        })
        .await?;

    Ok(result)
}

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
