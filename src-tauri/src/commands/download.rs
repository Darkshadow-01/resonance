use crate::auth::AuthState;
use crate::db::DbState;
use crate::download_manager::DownloadManager;
use crate::error::AppResult;
use tauri::State;

#[tauri::command]
pub async fn download_track(
    dm: State<'_, DownloadManager>,
    db: State<'_, DbState>,
    auth_state: State<'_, AuthState>,
    track_id: String,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    dm.download_track_recorded(&auth, &track_id, &db.conn).await
}

/// Reads ride the reader connection (WAL): a settings/downloads listing never
/// waits behind a write transaction. Async (ticket 13) so file-backed work
/// never runs on the main thread.
///
/// `sort_by` / `sort_dir` are allowlisted server-side (ticket 31): unknown
/// values are rejected before any SQL is built.
#[tauri::command]
pub async fn get_downloaded_tracks(
    sort_by: Option<String>,
    sort_dir: Option<String>,
    db: State<'_, DbState>,
) -> AppResult<Vec<crate::download_manager::DownloadedTrack>> {
    let sid = db.active_server_id()?;
    DownloadManager::get_all_downloaded(&db.reader, &sid, sort_by.as_deref(), sort_dir.as_deref())
}

#[tauri::command]
pub async fn delete_download(db: State<'_, DbState>, track_id: String) -> AppResult<()> {
    let sid = db.active_server_id()?;
    DownloadManager::delete_download_file(&db.conn, &sid, &track_id)
}

/// Clear the ACTIVE server's downloads (rows + files). Other servers' caches
/// are untouched — the server id is derived in Rust from active-server state,
/// so the invoke contract carries no argument.
#[tauri::command]
pub async fn clear_cache(db: State<'_, DbState>) -> AppResult<()> {
    let sid = db.active_server_id()?;
    DownloadManager::clear_server_cache(&db.conn, &sid)
}

/// Storage usage of the ACTIVE server only (settings/downloads UI).
/// Read-only → reader connection (WAL).
#[tauri::command]
pub async fn get_storage_usage(
    db: State<'_, DbState>,
) -> AppResult<crate::download_manager::StorageUsage> {
    let sid = db.active_server_id()?;
    DownloadManager::storage_usage(&db.reader, &sid)
}

#[tauri::command]
pub async fn download_album_tracks(
    dm: State<'_, DownloadManager>,
    db: State<'_, DbState>,
    auth_state: State<'_, AuthState>,
    album_id: String,
) -> AppResult<Vec<String>> {
    let auth = auth_state.get()?;
    dm.download_album_recorded(&auth, &album_id, &db.conn).await
}

// --- Ticket 15: persisted download settings -------------------------------

/// Configured cache cap in bytes (hydrated from the DB at startup,
/// default 10 GB). Read-only → in-memory value, no DB hit.
#[tauri::command]
pub async fn get_max_cache_size(dm: State<'_, DownloadManager>) -> AppResult<i64> {
    Ok(dm.get_max_cache_size().await)
}

/// Persist a new cache cap (`maxSizeBytes` must be positive) and enforce it
/// immediately by evicting down to the new limit.
#[tauri::command]
pub async fn set_max_cache_size(
    dm: State<'_, DownloadManager>,
    db: State<'_, DbState>,
    max_size_bytes: i64,
) -> AppResult<()> {
    dm.configure_max_cache_size(max_size_bytes, &db.conn).await
}

/// Configured download TTL in days (hydrated from the DB at startup,
/// default [`crate::download_manager::DEFAULT_DOWNLOAD_TTL_DAYS`]).
#[tauri::command]
pub async fn get_download_ttl(dm: State<'_, DownloadManager>) -> AppResult<u64> {
    Ok(dm.get_download_ttl_days().await)
}

/// Persist a new TTL in days (`ttlDays` in `1..=3650`) and sweep everything
/// already past it so the change takes effect right away.
#[tauri::command]
pub async fn set_download_ttl(
    dm: State<'_, DownloadManager>,
    db: State<'_, DbState>,
    ttl_days: u64,
) -> AppResult<()> {
    dm.configure_download_ttl(ttl_days, &db.conn).await
}

/// Manual TTL sweep (settings button): returns how many downloads were
/// removed. The same sweep runs automatically every few hours and at
/// startup, after the persisted settings have been hydrated.
#[tauri::command]
pub async fn cleanup_downloads(
    dm: State<'_, DownloadManager>,
    db: State<'_, DbState>,
) -> AppResult<u64> {
    dm.cleanup_expired(&db.conn).await
}

// --- Downloads directory (review: the default is a cache path) -------------

/// The directory new downloads are written to, the app's default, and whether
/// the user has overridden it (Settings → Storage).
#[tauri::command]
pub async fn get_downloads_dir(
    dm: State<'_, DownloadManager>,
) -> AppResult<crate::download_manager::DownloadsDirInfo> {
    Ok(dm.downloads_dir_info())
}

/// Adopt a user-chosen downloads directory: absolute, created if absent, and
/// persisted. Files already downloaded keep their recorded paths, so this
/// moves nothing.
#[tauri::command]
pub async fn set_downloads_dir(
    dm: State<'_, DownloadManager>,
    db: State<'_, DbState>,
    path: String,
) -> AppResult<crate::download_manager::DownloadsDirInfo> {
    dm.configure_downloads_dir(&path, &db.conn).await?;
    Ok(dm.downloads_dir_info())
}

/// Drop the override and return to the default (cache) directory.
#[tauri::command]
pub async fn reset_downloads_dir(
    dm: State<'_, DownloadManager>,
    db: State<'_, DbState>,
) -> AppResult<crate::download_manager::DownloadsDirInfo> {
    dm.reset_downloads_dir(&db.conn).await?;
    Ok(dm.downloads_dir_info())
}
