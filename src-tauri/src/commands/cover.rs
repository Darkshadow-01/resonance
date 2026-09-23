use crate::cover_cache::CoverCache;
use crate::error::AppResult;
use tauri::State;

#[tauri::command]
pub fn clear_cover_cache(cache: State<'_, CoverCache>) -> AppResult<()> {
    cache.clear()
}

#[tauri::command]
pub fn get_cover_cache_size(cache: State<'_, CoverCache>) -> AppResult<i64> {
    Ok(cache.cache_size_bytes())
}
