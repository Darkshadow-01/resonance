use crate::auth::AuthState;
use crate::commands::rate_limit::RateLimitState;
use crate::db::DbState;
use crate::error::AppResult;
use crate::subsonic_client::{AuthConfig, SubsonicClient, SyncApiClient};
use crate::sync_engine::{DeltaSyncResult, SyncEngine};
use tauri::{AppHandle, Emitter, State};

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
    auth_state.set(auth)
}

#[tauri::command]
pub async fn run_delta_sync(
    db: State<'_, DbState>,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
) -> AppResult<DeltaSyncResult> {
    let auth = auth_state.get()?;
    let engine = SyncEngine::new(&*client, &auth);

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
    client: State<'_, SubsonicClient>,
    app_handle: AppHandle,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    let engine = SyncEngine::new(&*client, &auth);

    let conn = &db_state.conn;
    engine
        .sync_all(conn, &|msg| {
            app_handle.emit("sync-progress", msg).unwrap_or_default();
        })
        .await
}

/// Ping a Subsonic server to verify connectivity and credentials.
/// Delegates to `SyncApiClient::ping`; the webview never handles credential-bearing URLs.
#[tauri::command]
pub async fn ping_server(
    rate_limit: State<'_, RateLimitState>,
    client: State<'_, SubsonicClient>,
    server_url: String,
    username: String,
    token: String,
    salt: String,
) -> AppResult<()> {
    rate_limit.check()?;

    let auth = AuthConfig {
        server_url,
        username,
        token,
        salt,
    };

    match client.ping(&auth).await {
        Ok(()) => {
            rate_limit.record_success();
            Ok(())
        }
        Err(crate::error::AppError::Authentication(_)) => {
            rate_limit.record_failure();
            Err(crate::error::AppError::Authentication(
                "Authentication failed".into(),
            ))
        }
        Err(e) => Err(e),
    }
}
