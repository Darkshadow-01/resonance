use crate::commands::sync::AuthState;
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
    dm.download_track_recorded(&auth, &track_id, &db.conn)
        .await
}

#[tauri::command]
pub fn get_downloaded_tracks(
    db: State<'_, DbState>,
) -> AppResult<Vec<crate::download_manager::DownloadedTrack>> {
    DownloadManager::get_all_downloaded(&db.conn)
}

#[tauri::command]
pub fn delete_download(db: State<'_, DbState>, track_id: String) -> AppResult<()> {
    DownloadManager::delete_download_file(&db.conn, &track_id)
}

#[tauri::command]
pub fn clear_cache(db: State<'_, DbState>) -> AppResult<()> {
    DownloadManager::clear_all_cache(&db.conn)
}

#[tauri::command]
pub fn get_storage_usage(
    db: State<'_, DbState>,
) -> AppResult<crate::download_manager::StorageUsage> {
    DownloadManager::storage_usage(&db.conn)
}

#[tauri::command]
pub fn evict_cache(
    dm: State<'_, DownloadManager>,
    db: State<'_, DbState>,
) -> AppResult<()> {
    let conn = db.conn.lock().map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let rt = tokio::runtime::Handle::current();
    rt.block_on(dm.evict_if_needed(&conn))
}

#[tauri::command]
pub async fn set_max_cache_size(
    dm: State<'_, DownloadManager>,
    max_size: i64,
) -> AppResult<()> {
    dm.set_max_cache_size(max_size).await;
    Ok(())
}

#[tauri::command]
pub async fn get_max_cache_size(dm: State<'_, DownloadManager>) -> AppResult<i64> {
    Ok(dm.get_max_cache_size().await)
}

#[tauri::command]
pub async fn download_album_tracks(
    dm: State<'_, DownloadManager>,
    db: State<'_, DbState>,
    auth_state: State<'_, AuthState>,
    album_id: String,
) -> AppResult<Vec<String>> {
    let auth = auth_state.get()?;
    dm.download_album_recorded(&auth, &album_id, &db.conn)
        .await
}
