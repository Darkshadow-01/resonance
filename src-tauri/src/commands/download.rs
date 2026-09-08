use crate::commands::sync::AuthState;
use crate::db::DbState;
use crate::download_manager::{self, DownloadManager, DownloadedTrack, LruTrack};
use crate::error::AppResult;
use serde::Serialize;
use tauri::State;

#[derive(Serialize)]
pub struct DownloadStatusInfo {
    pub track_id: String,
    pub status: String,
    pub file_path: Option<String>,
    pub file_size: i64,
}

#[derive(Serialize)]
pub struct StorageUsage {
    pub cache_size_bytes: i64,
    pub track_count: i64,
}

#[tauri::command]
pub async fn download_track(
    dm: State<'_, DownloadManager>,
    db: State<'_, DbState>,
    auth_state: State<'_, AuthState>,
    track_id: String,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    let dest_path = {
        let _conn = db
            .conn
            .lock()
            .map_err(|e| crate::error::AppError::System(e.to_string()))?;
        let ext = "mp3";
        dm.get_downloads_dir().join(format!("{}.{}", track_id, ext))
    };

    dm.download_track(&auth, &track_id, dest_path.clone())
        .await?;

    let file_size = std::fs::metadata(&dest_path)
        .map(|m| m.len() as i64)
        .unwrap_or(0);

    {
        let conn = db
            .conn
            .lock()
            .map_err(|e| crate::error::AppError::System(e.to_string()))?;
        download_manager::update_download_status(
            &conn,
            &track_id,
            "completed",
            &dest_path.to_string_lossy(),
            file_size,
        )?;
    }

    Ok(())
}

#[tauri::command]
pub async fn cancel_download(_dm: State<'_, DownloadManager>, _track_id: String) -> AppResult<()> {
    Ok(())
}

#[tauri::command]
pub fn get_download_status(db: State<'_, DbState>) -> AppResult<Vec<DownloadStatusInfo>> {
    let conn = db
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;

    let mut stmt =
        conn.prepare("SELECT track_id, status, file_path, file_size FROM track_downloads")?;

    let statuses = stmt
        .query_map([], |row| {
            Ok(DownloadStatusInfo {
                track_id: row.get(0)?,
                status: row.get(1)?,
                file_path: row.get(2)?,
                file_size: row.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(statuses)
}

#[tauri::command]
pub fn is_track_downloaded(db: State<'_, DbState>, track_id: String) -> AppResult<bool> {
    let conn = db
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    download_manager::is_track_downloaded(&conn, &track_id)
}

#[tauri::command]
pub fn get_downloaded_tracks(db: State<'_, DbState>) -> AppResult<Vec<DownloadedTrack>> {
    let conn = db
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    download_manager::get_downloaded_tracks(&conn)
}

#[tauri::command]
pub fn delete_download(
    _dm: State<'_, DownloadManager>,
    db: State<'_, DbState>,
    track_id: String,
) -> AppResult<()> {
    let conn = db
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;

    let file_path: Option<String> = conn
        .query_row(
            "SELECT file_path FROM track_downloads WHERE track_id = ?1",
            rusqlite::params![track_id],
            |row| row.get(0),
        )
        .ok();

    if let Some(path) = file_path {
        let _ = std::fs::remove_file(&path);
    }

    download_manager::remove_download(&conn, &track_id)?;
    Ok(())
}

#[tauri::command]
pub fn get_cache_size(db: State<'_, DbState>) -> AppResult<i64> {
    let conn = db
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    download_manager::get_cache_size(&conn)
}

#[tauri::command]
pub fn clear_cache(_dm: State<'_, DownloadManager>, db: State<'_, DbState>) -> AppResult<()> {
    let conn = db
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;

    let tracks = download_manager::get_downloaded_tracks(&conn)?;
    for track in &tracks {
        let _ = std::fs::remove_file(&track.file_path);
    }

    conn.execute("DELETE FROM track_downloads", [])?;
    Ok(())
}

#[tauri::command]
pub fn get_storage_usage(db: State<'_, DbState>) -> AppResult<StorageUsage> {
    let conn = db
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;

    let cache_size = download_manager::get_cache_size(&conn)?;
    let track_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM track_downloads WHERE status = 'completed'",
        [],
        |row| row.get(0),
    )?;

    Ok(StorageUsage {
        cache_size_bytes: cache_size,
        track_count,
    })
}

#[tauri::command]
pub fn get_lru_tracks(db: State<'_, DbState>, count: i64) -> AppResult<Vec<LruTrack>> {
    let conn = db
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    download_manager::get_lru_tracks_for_eviction(&conn, count)
}

#[tauri::command]
pub fn evict_cache(dm: State<'_, DownloadManager>, db: State<'_, DbState>) -> AppResult<()> {
    let conn = db
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let rt = tokio::runtime::Handle::current();
    rt.block_on(dm.evict_if_needed(&conn))
}

#[tauri::command]
pub async fn set_max_cache_size(dm: State<'_, DownloadManager>, max_size: i64) -> AppResult<()> {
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

    let track_ids = {
        let conn = db
            .conn
            .lock()
            .map_err(|e| crate::error::AppError::System(e.to_string()))?;

        let mut stmt = conn.prepare("SELECT id FROM tracks WHERE album_id = ?1")?;
        let ids: Vec<String> = stmt
            .query_map(rusqlite::params![album_id], |row| row.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        ids
    };

    let mut enqueued = Vec::new();

    for track_id in track_ids {
        let is_downloaded = {
            let conn = db
                .conn
                .lock()
                .map_err(|e| crate::error::AppError::System(e.to_string()))?;
            download_manager::is_track_downloaded(&conn, &track_id)?
        };

        if !is_downloaded {
            let dest_path = dm.get_downloads_dir().join(format!("{}.mp3", track_id));
            dm.download_track(&auth, &track_id, dest_path.clone()).await?;

            let file_size = std::fs::metadata(&dest_path)
                .map(|m| m.len() as i64)
                .unwrap_or(0);

            {
                let conn = db
                    .conn
                    .lock()
                    .map_err(|e| crate::error::AppError::System(e.to_string()))?;
                download_manager::update_download_status(
                    &conn,
                    &track_id,
                    "completed",
                    &dest_path.to_string_lossy(),
                    file_size,
                )?;
            }

            enqueued.push(track_id);
        }
    }

    Ok(enqueued)
}
