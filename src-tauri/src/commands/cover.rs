use crate::cover_cache::CoverCache;
use crate::error::{AppError, AppResult};
use tauri::State;

/// Clearing walks and deletes every cached cover file — sync IO runs on the
/// blocking pool (the clone shares the live LRU index) so no async worker
/// sits inside `remove_dir_all`.
#[tauri::command]
pub async fn clear_cover_cache(cache: State<'_, CoverCache>) -> AppResult<()> {
    let cache = (*cache).clone();
    tokio::task::spawn_blocking(move || cache.clear())
        .await
        .map_err(|e| AppError::System(e.to_string()))?
}

/// First call may hydrate the index with a full directory listing — same
/// reasoning as `clear_cover_cache`: off the async workers, never the main
/// thread (ticket 13).
#[tauri::command]
pub async fn get_cover_cache_size(cache: State<'_, CoverCache>) -> AppResult<i64> {
    let cache = (*cache).clone();
    tokio::task::spawn_blocking(move || Ok(cache.cache_size_bytes()))
        .await
        .map_err(|e| AppError::System(e.to_string()))?
}
