//! Where the app keeps its files.
//!
//! The core never resolves a path: on Linux that is XDG, on Android it is
//! the app's data directory, and only the shell knows which it is. So the
//! path decision lives here, in the shell, and the core is handed the result.

use std::path::PathBuf;

use tauri::Manager;

/// Path of the cover cache's directory.
///
/// Covers are re-fetchable, so this is a *cache* path — one the system is
/// allowed to clear — unlike the database, which lives in the data
/// directory.
pub fn covers_dir(app_handle: &tauri::AppHandle) -> PathBuf {
    app_handle
        .path()
        .app_cache_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("covers")
}

/// Path of the downloads directory.
///
/// Downloads default to an application *cache* directory. That is a deliberate
/// choice with a consequence the settings UI states: a cache directory is one
/// the OS (or a cleaner) may remove, so an offline download kept under it can
/// vanish. The user-facing fix is the override below.
pub fn downloads_dir(app_handle: &tauri::AppHandle) -> PathBuf {
    app_handle
        .path()
        .app_cache_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("downloads")
}

/// Path of the app's SQLite file. Shared by the database and by any other
/// state that must open the same file (e.g. `RateLimitState`).
pub fn default_db_path(app_handle: &tauri::AppHandle) -> PathBuf {
    app_handle
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("resonance.sqlite")
}
